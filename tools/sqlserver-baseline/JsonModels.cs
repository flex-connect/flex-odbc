using System.Text.Json;

namespace SqlServerBaseline;

/// <summary>One captured baseline file. Written by the capture tool and read by the test harness.</summary>
internal sealed class BaselineDocument
{
    public int SchemaVersion { get; set; } = 1;
    public CapturedWith CapturedWith { get; set; } = new();
    public List<ScenarioRecord> Scenarios { get; set; } = new();
}

/// <summary>Describes the environment that produced the baselines. Never contains credentials.</summary>
internal sealed class CapturedWith
{
    public string Tool { get; set; } = "sqlserver-baseline/1";
    public string Driver { get; set; } = "";
    public string DriverVersion { get; set; } = "";
    public string DbmsName { get; set; } = "";
    public string DbmsVersion { get; set; } = "";
    public string Server { get; set; } = "";
    public string Database { get; set; } = "";
    public string OdbcVersion { get; set; } = "SQL_OV_ODBC3";
    /// <summary>The capture process's active code page (GetACP); 65001 under the UTF-8 manifest.</summary>
    public int ActiveCodePage { get; set; }
}

/// <summary>An ordered call sequence and the responses SQL Server returned for it.</summary>
internal sealed class ScenarioRecord
{
    public string Name { get; set; } = "";
    public int Phase { get; set; }
    public string Replay { get; set; } = "flex";
    public string Portability { get; set; } = "portable";
    public List<StepRecord> Steps { get; set; } = new();
}

/// <summary>One call in a scenario, with the ODBC-visible outcome.</summary>
internal sealed class StepRecord
{
    public string Id { get; set; } = "";
    public string Call { get; set; } = "";
    public string Role { get; set; } = "assert";
    public Dictionary<string, object?> Args { get; set; } = new();
    public string Return { get; set; } = "";
    public int ReturnCode { get; set; }
    public string? SqlState { get; set; }
    public int? NativeError { get; set; }
    public string? Message { get; set; }
    public string Origin { get; set; } = "driver";
    public List<string> Match { get; set; } = new();
    public Dictionary<string, object?>? Result { get; set; }
    public List<DiagRecord>? Diagnostics { get; set; }
}

internal sealed class DiagRecord
{
    public string SqlState { get; set; } = "";
    public int NativeError { get; set; }
    public string Message { get; set; } = "";
}

/// <summary>Captured query cases and their expected result rows.</summary>
internal sealed class QueryBaselineDocument
{
    public int SchemaVersion { get; set; } = 2;
    public CapturedWith CapturedWith { get; set; } = new();
    public List<QueryCaseRecord> Cases { get; set; } = new();
}

/// <summary>One query and the rows SQL Server returned for it.</summary>
internal sealed class QueryCaseRecord
{
    public string Name { get; set; } = "";
    public string Sql { get; set; } = "";
    public bool Ordered { get; set; } = true;
    /// <summary>Authoring <c># readAs:</c>; null means the schema default (char).</summary>
    public string? ReadAs { get; set; }
    /// <summary>Authoring <c># execAs:</c>; null means the schema default (char).</summary>
    public string? ExecAs { get; set; }
    /// <summary>
    /// Authoring <c># parameters:</c>; null means a parameterless case and is
    /// omitted by the serializer. The records are also emitted on the case.
    /// </summary>
    public List<QueryParameterRecord>? Parameters { get; set; }
    public List<QueryColumnRecord> Columns { get; set; } = new();
    /// <summary>A null element is a SQL_NULL_DATA cell.</summary>
    public List<List<string?>> Rows { get; set; } = new();
}

/// <summary>
/// One input parameter binding from an authoring <c># parameters:</c> line.
/// The shape is the harness's <c>ParameterBindingRecord</c>: the typed
/// single-variant <see cref="Value"/> is parsed by
/// <c>parameter_baselines.rs::ParameterValue::parse</c>, and the capture tool
/// rejects a variant its C type cannot carry rather than emitting it.
/// </summary>
internal sealed class QueryParameterRecord
{
    public ushort Number { get; set; }
    public short ValueType { get; set; }
    public short ParameterType { get; set; }
    public ulong ColumnSize { get; set; }
    public short DecimalDigits { get; set; }
    /// <summary>A single-variant object: text, integer, double, or timestamp.</summary>
    public JsonElement Value { get; set; }
}

/// <summary>One result column and the SQLDescribeCol metadata to assert.</summary>
internal sealed class QueryColumnRecord
{
    public string Name { get; set; } = "";
    public short TypeCode { get; set; }
    public ulong ColumnSize { get; set; }
    public short DecimalDigits { get; set; }
    public bool Nullable { get; set; }
}
