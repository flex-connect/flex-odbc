namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>An exact decimal: Unscaled * 10^-Scale.</summary>
    public sealed record DecimalValue(long Unscaled, int Scale);
}
