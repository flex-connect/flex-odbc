namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// Calendar date components. SQL_TYPE_DATE has no time or time zone.
/// </summary>
public sealed record DateValue(int Year, uint Month, uint Day);
