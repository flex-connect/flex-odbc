#!/usr/bin/env pwsh
<#
.SYNOPSIS
Regenerate test-harness expected results from SQL Server.

.DESCRIPTION
Loads test-harness/data/customers.csv and orders.csv into a SQL Server
database, then runs every query in test-harness/data/expected/*.csv through
the installed SQL Server ODBC driver and rewrites each file with the rows SQL
Server returned. The first line of every expected file must be:

    # query: <the SQL to run>

The source CSVs and expected files are the checked-in fixtures; this script
only regenerates the expected rows.

.PARAMETER StartContainer
Create the container if it does not exist, or start it if it is stopped. The
SA password is taken from -SaPassword, MSSQL_SA_PASSWORD, or the container's
environment when the container already exists.

.EXAMPLE
$env:MSSQL_SA_PASSWORD = 'YourStrong!Passw0rd'
.\scripts\sqlserver-baseline.ps1 -StartContainer

.EXAMPLE
.\scripts\sqlserver-baseline.ps1 -Driver "ODBC Driver 18 for SQL Server"
#>
[CmdletBinding()]
param(
    [string]$ContainerName = "sql_server_dev",
    [string]$Server = "localhost,1433",
    [string]$Database = "flex_odbc_test",
    [string]$Driver,
    [string]$SaPassword = $env:MSSQL_SA_PASSWORD,
    [string]$DataDir,
    [switch]$StartContainer,
    [string]$Image = "mcr.microsoft.com/mssql/server:2022-latest"
)

$ErrorActionPreference = "Stop"
# The script checks $LASTEXITCODE itself, so an expected non-zero exit must not
# become a terminating error when the caller enables this preference.
$PSNativeCommandUseErrorActionPreference = $false
$invariant = [System.Globalization.CultureInfo]::InvariantCulture

# Windows PowerShell 5.1 leaves $PSScriptRoot empty in a param() default when
# the script is [CmdletBinding()], so resolve the default here instead.
if (-not $DataDir) {
    $DataDir = Join-Path $PSScriptRoot "..\test-harness\data"
}

if (-not $Driver) {
    # Get-OdbcDriver without -Platform lists both 32- and 64-bit entries; pick
    # the ones this process can actually load.
    $platform = if ([Environment]::Is64BitProcess) { "64-bit" } else { "32-bit" }
    $installed = @()
    try {
        $installed = @(
            Get-OdbcDriver -Platform $platform |
                ForEach-Object { $_.Name } |
                Select-Object -Unique
        )
    } catch {
        # Get-OdbcDriver is Windows-only.
    }
    foreach ($candidate in @(
        "ODBC Driver 18 for SQL Server",
        "ODBC Driver 17 for SQL Server",
        "SQL Server"
    )) {
        if ($installed -contains $candidate) {
            $Driver = $candidate
            break
        }
    }
    if (-not $Driver) {
        throw "No SQL Server ODBC driver found; pass -Driver."
    }
}
Write-Host "using ODBC driver: $Driver"

if ($Database -notmatch '^[A-Za-z0-9_]+$') {
    throw "Database name '$Database' must contain only letters, digits, and underscores."
}
if (-not (Test-Path -LiteralPath (Join-Path $DataDir "expected"))) {
    throw "Expected data directory not found: $(Join-Path $DataDir 'expected')"
}

Add-Type -AssemblyName System.Data

function Get-ContainerSaPassword {
    param([string]$Name)

    $json = & docker inspect $Name --format '{{json .Config.Env}}' 2>$null
    if ($LASTEXITCODE -ne 0 -or -not $json) {
        return $null
    }
    foreach ($variable in ($json | ConvertFrom-Json)) {
        if ($variable -like "MSSQL_SA_PASSWORD=*") {
            return $variable.Substring("MSSQL_SA_PASSWORD=".Length)
        }
        if ($variable -like "SA_PASSWORD=*") {
            return $variable.Substring("SA_PASSWORD=".Length)
        }
    }
    return $null
}

function Start-SqlServerContainer {
    $running = & docker ps --filter "name=^/${ContainerName}$" --format "{{.Names}}"
    if ($LASTEXITCODE -ne 0) {
        throw "docker is not available."
    }
    if ($running) {
        return
    }

    & docker inspect $ContainerName *> $null
    if ($LASTEXITCODE -eq 0) {
        & docker start $ContainerName | Out-Null
        if ($LASTEXITCODE -ne 0) {
            throw "Could not start container '$ContainerName'."
        }
        return
    }

    if (-not $SaPassword) {
        throw "Set -SaPassword or MSSQL_SA_PASSWORD to create container '$ContainerName'."
    }
    # Pass the password through the environment rather than argv so it does not
    # show up in the docker process command line.
    $previousPassword = $env:MSSQL_SA_PASSWORD
    $env:MSSQL_SA_PASSWORD = $SaPassword
    try {
        & docker run -d --name $ContainerName `
            -e "ACCEPT_EULA=Y" `
            -e "MSSQL_SA_PASSWORD" `
            -p "1433:1433" `
            $Image | Out-Null
        $runExitCode = $LASTEXITCODE
    } finally {
        $env:MSSQL_SA_PASSWORD = $previousPassword
    }
    if ($runExitCode -ne 0) {
        throw "Could not create container '$ContainerName'."
    }
}

function New-OdbcConnection {
    param([string]$TargetDatabase)

    $connectionString = "Driver={$Driver};Server=$Server;Database=$TargetDatabase;Uid=sa;Pwd=$SaPassword;"
    if ($Driver -match 'ODBC Driver 1[78]') {
        $connectionString += "TrustServerCertificate=yes;"
    }
    $connection = [System.Data.Odbc.OdbcConnection]::new($connectionString)
    $connection.Open()
    return $connection
}

function Add-Parameter {
    param(
        [System.Data.Odbc.OdbcCommand]$Command,
        [string]$Name,
        [System.Data.Odbc.OdbcType]$Type,
        [int]$Size = 0
    )

    if ($Size -gt 0) {
        [void]$Command.Parameters.Add($Name, $Type, $Size)
    } else {
        [void]$Command.Parameters.Add($Name, $Type)
    }
}

function Load-Customers {
    param(
        [System.Data.Odbc.OdbcConnection]$Connection,
        [string]$Path
    )

    $rows = Import-Csv -LiteralPath $Path
    $command = $Connection.CreateCommand()
    $command.CommandText = @"
INSERT INTO dbo.customers
    (customer_id, name, country, created_at, credit_limit, active, rating)
VALUES (?, ?, ?, ?, ?, ?, ?)
"@
    Add-Parameter $command "@customer_id" ([System.Data.Odbc.OdbcType]::Int)
    Add-Parameter $command "@name" ([System.Data.Odbc.OdbcType]::NVarChar) 64
    Add-Parameter $command "@country" ([System.Data.Odbc.OdbcType]::VarChar) 2
    Add-Parameter $command "@created_at" ([System.Data.Odbc.OdbcType]::DateTime)
    Add-Parameter $command "@credit_limit" ([System.Data.Odbc.OdbcType]::Decimal)
    Add-Parameter $command "@active" ([System.Data.Odbc.OdbcType]::Bit)
    Add-Parameter $command "@rating" ([System.Data.Odbc.OdbcType]::Double)

    foreach ($row in $rows) {
        $command.Parameters[0].Value = [int]::Parse($row.customer_id, $invariant)
        $command.Parameters[1].Value = $row.name
        $command.Parameters[2].Value = $row.country
        # The CSV timestamps are UTC wall-clock values. Drop the Z and parse
        # the literal value so no local-time conversion happens on bind.
        $command.Parameters[3].Value = [datetime]::ParseExact(
            ($row.created_at -replace 'Z$', ''),
            "yyyy-MM-ddTHH:mm:ss",
            $invariant,
            [System.Globalization.DateTimeStyles]::None
        )
        $command.Parameters[4].Value = [decimal]::Parse($row.credit_limit, $invariant)
        $command.Parameters[5].Value = ($row.active -eq "true")
        $command.Parameters[6].Value = [double]::Parse($row.rating, $invariant)
        [void]$command.ExecuteNonQuery()
    }
    return $rows.Count
}

function Load-Orders {
    param(
        [System.Data.Odbc.OdbcConnection]$Connection,
        [string]$Path
    )

    $rows = Import-Csv -LiteralPath $Path
    $command = $Connection.CreateCommand()
    $command.CommandText = @"
INSERT INTO dbo.orders
    (order_id, customer_id, revenue, order_ts, discount_rate, quantity, paid)
VALUES (?, ?, ?, ?, ?, ?, ?)
"@
    Add-Parameter $command "@order_id" ([System.Data.Odbc.OdbcType]::Int)
    Add-Parameter $command "@customer_id" ([System.Data.Odbc.OdbcType]::Int)
    Add-Parameter $command "@revenue" ([System.Data.Odbc.OdbcType]::Decimal)
    Add-Parameter $command "@order_ts" ([System.Data.Odbc.OdbcType]::DateTime)
    Add-Parameter $command "@discount_rate" ([System.Data.Odbc.OdbcType]::Double)
    Add-Parameter $command "@quantity" ([System.Data.Odbc.OdbcType]::Int)
    Add-Parameter $command "@paid" ([System.Data.Odbc.OdbcType]::Bit)

    foreach ($row in $rows) {
        $command.Parameters[0].Value = [int]::Parse($row.order_id, $invariant)
        $command.Parameters[1].Value = [int]::Parse($row.customer_id, $invariant)
        $command.Parameters[2].Value = [decimal]::Parse($row.revenue, $invariant)
        # The CSV timestamps are UTC wall-clock values. Drop the Z and parse
        # the literal value so no local-time conversion happens on bind.
        $command.Parameters[3].Value = [datetime]::ParseExact(
            ($row.order_ts -replace 'Z$', ''),
            "yyyy-MM-ddTHH:mm:ss",
            $invariant,
            [System.Globalization.DateTimeStyles]::None
        )
        $command.Parameters[4].Value = [double]::Parse($row.discount_rate, $invariant)
        $command.Parameters[5].Value = [int]::Parse($row.quantity, $invariant)
        $command.Parameters[6].Value = ($row.paid -eq "true")
        [void]$command.ExecuteNonQuery()
    }
    return $rows.Count
}

function Format-Cell {
    param(
        [object]$Value,
        [Type]$Type
    )

    if ($null -eq $Value -or $Value -is [System.DBNull]) {
        return ""
    }

    switch ($Type.FullName) {
        "System.Boolean" { if ([bool]$Value) { "true" } else { "false" } }
        "System.DateTime" {
            ([datetime]$Value).ToString("yyyy-MM-ddTHH:mm:ssZ", $invariant)
        }
        "System.Decimal" {
            ([decimal]$Value).ToString("0.00", $invariant)
        }
        "System.Double" {
            ([double]$Value).ToString("0.0############", $invariant)
        }
        "System.Single" {
            ([single]$Value).ToString("0.0############", $invariant)
        }
        default {
            [Convert]::ToString($Value, $invariant)
        }
    }
}

function Update-ExpectedResults {
    param(
        [System.Data.Odbc.OdbcConnection]$Connection,
        [string]$Directory
    )

    $files = Get-ChildItem -LiteralPath $Directory -Filter "*.csv" | Sort-Object Name
    foreach ($file in $files) {
        $lines = [System.IO.File]::ReadAllLines($file.FullName)
        if ($lines.Count -eq 0 -or $lines[0] -notmatch '^# query:\s*(.+)$') {
            throw "$($file.FullName): first line must be '# query: <sql>'."
        }
        $query = $Matches[1]

        $command = $Connection.CreateCommand()
        $command.CommandText = $query
        $reader = $command.ExecuteReader()
        try {
            $output = [System.Collections.Generic.List[string]]::new()
            $output.Add($lines[0])

            $header = @(
                for ($i = 0; $i -lt $reader.FieldCount; $i++) {
                    $reader.GetName($i)
                }
            )
            foreach ($name in $header) {
                if ($name -match '[,"\r\n]') {
                    throw "$($file.Name): column name '$name' contains a comma, quote, or newline; the fixture CSV format does not support quoting."
                }
            }
            $output.Add(($header -join ","))

            while ($reader.Read()) {
                $cells = @(
                    for ($i = 0; $i -lt $reader.FieldCount; $i++) {
                        Format-Cell $reader.GetValue($i) $reader.GetFieldType($i)
                    }
                )
                for ($i = 0; $i -lt $cells.Count; $i++) {
                    if ($cells[$i] -match '[,"\r\n]') {
                        throw "$($file.Name): column '$($header[$i])' contains a comma, quote, or newline; the fixture CSV format does not support quoting."
                    }
                }
                $output.Add(($cells -join ","))
            }

            $utf8 = [System.Text.UTF8Encoding]::new($false)
            $text = (($output -join "`n") + "`n")
            [System.IO.File]::WriteAllText($file.FullName, $text, $utf8)
            Write-Host "regenerated $($file.Name)"
        } finally {
            $reader.Close()
        }
    }
}

if ($StartContainer) {
    Start-SqlServerContainer
}
if (-not $SaPassword) {
    $SaPassword = Get-ContainerSaPassword $ContainerName
}
if (-not $SaPassword) {
    throw "Set -SaPassword or MSSQL_SA_PASSWORD (and ensure container '$ContainerName' exists)."
}

$ready = $false
$deadline = [datetime]::UtcNow.AddSeconds(90)
$lastError = $null
$loginFailureSince = $null
while (-not $ready -and [datetime]::UtcNow -lt $deadline) {
    try {
        $probe = New-OdbcConnection "master"
        $probe.Close()
        $ready = $true
    } catch {
        $lastError = $_.Exception.Message
        $loginFailure = $false
        if ($_.Exception -is [System.Data.Odbc.OdbcException]) {
            foreach ($odbcError in $_.Exception.Errors) {
                if ($odbcError.SQLState -eq "28000" -or $odbcError.NativeError -eq 18456) {
                    $loginFailure = $true
                }
            }
        }
        if ($loginFailure) {
            if (-not $loginFailureSince) {
                $loginFailureSince = [datetime]::UtcNow
            } elseif (([datetime]::UtcNow - $loginFailureSince).TotalSeconds -ge 45) {
                throw "SQL Server rejected the login; check -SaPassword/MSSQL_SA_PASSWORD. $lastError"
            }
        } else {
            $loginFailureSince = $null
        }
        Start-Sleep -Seconds 2
    }
}
if (-not $ready) {
    throw "SQL Server at $Server did not accept connections within 90 seconds. Last error: $lastError"
}

$master = New-OdbcConnection "master"
try {
    $command = $master.CreateCommand()
    $command.CommandText = "IF DB_ID(N'$Database') IS NULL CREATE DATABASE [$Database]"
    [void]$command.ExecuteNonQuery()
} finally {
    $master.Close()
}

$connection = New-OdbcConnection $Database
try {
    $command = $connection.CreateCommand()
    $command.CommandText = @"
IF OBJECT_ID(N'dbo.orders', N'U') IS NOT NULL DROP TABLE dbo.orders;
IF OBJECT_ID(N'dbo.customers', N'U') IS NOT NULL DROP TABLE dbo.customers;
CREATE TABLE dbo.customers (
    customer_id INT NOT NULL CONSTRAINT PK_customers PRIMARY KEY,
    name NVARCHAR(64) NOT NULL,
    country VARCHAR(2) NOT NULL,
    created_at DATETIME NOT NULL,
    credit_limit DECIMAL(10,2) NOT NULL,
    active BIT NOT NULL,
    rating FLOAT NOT NULL
);
CREATE TABLE dbo.orders (
    order_id INT NOT NULL CONSTRAINT PK_orders PRIMARY KEY,
    customer_id INT NOT NULL,
    revenue DECIMAL(10,2) NOT NULL,
    order_ts DATETIME NOT NULL,
    discount_rate FLOAT NOT NULL,
    quantity INT NOT NULL,
    paid BIT NOT NULL,
    CONSTRAINT FK_orders_customers FOREIGN KEY (customer_id)
        REFERENCES dbo.customers (customer_id)
);
"@
    [void]$command.ExecuteNonQuery()

    $customers = Load-Customers $connection (Join-Path $DataDir "customers.csv")
    $orders = Load-Orders $connection (Join-Path $DataDir "orders.csv")
    Write-Host "loaded $customers customers and $orders orders into $Database"

    Update-ExpectedResults $connection (Join-Path $DataDir "expected")
} finally {
    $connection.Close()
}
