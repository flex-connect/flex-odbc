namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>
    /// Date and time components. The fixture timestamps are UTC (the CSV literal
    /// Z is dropped); SQL_TYPE_TIMESTAMP has no time zone on the wire.
    /// </summary>
    public sealed record TimestampValue(
        int Year,
        uint Month,
        uint Day,
        uint Hour,
        uint Minute,
        uint Second,
        uint Nanosecond);
}
