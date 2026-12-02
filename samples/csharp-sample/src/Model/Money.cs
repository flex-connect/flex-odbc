using System;
using System.Globalization;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>Exact decimal parsing at a fixed scale.</summary>
    public static class Money
    {
        public static DecimalValue ParseDecimal(string value, int scale)
        {
            if (scale < 0)
            {
                throw new FormatException($"invalid decimal scale {scale}");
            }

            string text = value.Trim();
            long sign = 1;
            if (text.StartsWith("-", StringComparison.Ordinal))
            {
                sign = -1;
                text = text[1..];
            }
            int dot = text.IndexOf('.');
            string whole = dot >= 0 ? text[..dot] : text;
            string fraction = dot >= 0 ? text[(dot + 1)..] : string.Empty;
            if (fraction.Length > scale)
            {
                throw new FormatException($"invalid decimal value {value}");
            }
            long wholeValue = whole.Length == 0
                ? 0
                : long.Parse(whole, NumberStyles.Integer, CultureInfo.InvariantCulture);
            string padded = fraction.PadRight(scale, '0');
            long fractionValue = padded.Length == 0
                ? 0
                : long.Parse(padded, NumberStyles.Integer, CultureInfo.InvariantCulture);
            long factor = 1;
            for (int index = 0; index < scale; index++)
            {
                factor = checked(factor * 10);
            }
            long unscaled = checked(sign * (checked(wholeValue * factor) + fractionValue));
            return new DecimalValue(unscaled, scale);
        }
    }
}
