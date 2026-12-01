# Regenerate the checked-in C# and Java protobuf sources from proto/driver.proto.
#
# Rust code is generated at build time by crates/flex-odbc-proto/build.rs and is
# not handled here.
$ErrorActionPreference = "Stop"

$RepoRoot = Split-Path -Parent $PSScriptRoot
$ProtoDirectory = Join-Path $RepoRoot "proto"
$ProtoFile = "driver.proto"
$CSharpOutput = Join-Path $RepoRoot "samples\csharp-sample\src\proto-gen"
$JavaOutput = Join-Path $RepoRoot "samples\java-sample\src\main\java"

New-Item -ItemType Directory -Force -Path $CSharpOutput | Out-Null
New-Item -ItemType Directory -Force -Path $JavaOutput | Out-Null

if (-not (Get-Command protoc -ErrorAction SilentlyContinue)) {
    Write-Host "protoc was not found. Install Protocol Buffers; the Rust build uses a vendored copy and does not need it." -ForegroundColor Red
    exit 1
}

Write-Host "Compiling $ProtoFile for C# and Java..." -ForegroundColor Cyan

Push-Location $ProtoDirectory
try {
    protoc -I . --csharp_out=$CSharpOutput $ProtoFile
    protoc -I . --java_out=$JavaOutput $ProtoFile
} finally {
    Pop-Location
}

Write-Host "Regenerated C# and Java protobuf sources." -ForegroundColor Green
