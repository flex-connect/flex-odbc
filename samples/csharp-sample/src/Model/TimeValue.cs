namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// Clock time components. SQL_TYPE_TIME has no date or time zone.
/// </summary>
public sealed record TimeValue(uint Hour, uint Minute, uint Second, uint Nanosecond);
