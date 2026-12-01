using System;
using System.Globalization;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>Exact money parsing and formatting with cents.</summary>
    public static class Money
    {
        public static long ParseCents(string value)
        {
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
            if (fraction.Length > 2)
            {
                throw new FormatException($"invalid money value {value}");
            }
            long wholeValue = whole.Length == 0
                ? 0
                : long.Parse(whole, NumberStyles.Integer, CultureInfo.InvariantCulture);
            long fractionValue = long.Parse(
                fraction.PadRight(2, '0'),
                NumberStyles.Integer,
                CultureInfo.InvariantCulture);
            return checked(sign * (wholeValue * 100 + fractionValue));
        }

        public static string FormatCents(long cents)
        {
            string sign = cents < 0 ? "-" : string.Empty;
            long value = cents < 0 ? -cents : cents;
            return $"{sign}{value / 100}.{value % 100:00}";
        }
    }
}
