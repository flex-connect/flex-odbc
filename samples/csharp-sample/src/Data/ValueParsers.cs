using System;
using System.Globalization;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Data
{
    /// <summary>Field parsers for the fixture CSV files.</summary>
    public static class ValueParsers
    {
        public static long ParseI64(string value)
        {
            return long.Parse(value, NumberStyles.Integer, CultureInfo.InvariantCulture);
        }

        public static double ParseF64(string value)
        {
            double parsed = double.Parse(value, NumberStyles.Float, CultureInfo.InvariantCulture);
            if (!double.IsFinite(parsed))
            {
                throw new FormatException($"invalid number {value}");
            }
            return parsed;
        }

        public static bool ParseBool(string value)
        {
            return value.ToLowerInvariant() switch
            {
                "true" or "1" => true,
                "false" or "0" => false,
                _ => throw new FormatException($"invalid boolean {value}"),
            };
        }

        /// <summary>
        /// Parse YYYY-MM-DDTHH:MM:SSZ into components. The literal Z is dropped:
        /// SQL_TYPE_TIMESTAMP has no time zone on the wire.
        /// </summary>
        public static TimestampValue ParseTimestamp(string value)
        {
            string text = value.Trim();
            bool validShape = text.Length == 20
                && text[4] == '-'
                && text[7] == '-'
                && text[10] == 'T'
                && text[13] == ':'
                && text[16] == ':'
                && text[19] == 'Z'
                && IsDigits(text, 0, 4)
                && IsDigits(text, 5, 2)
                && IsDigits(text, 8, 2)
                && IsDigits(text, 11, 2)
                && IsDigits(text, 14, 2)
                && IsDigits(text, 17, 2);
            bool validRanges = false;
            if (validShape)
            {
                int year = Number(text, 0, 4);
                int month = Number(text, 5, 2);
                int day = Number(text, 8, 2);
                int hour = Number(text, 11, 2);
                int minute = Number(text, 14, 2);
                int second = Number(text, 17, 2);
                bool validDate = day >= 1
                    && day <= DaysInMonth(year, month);
                validRanges = validDate
                    && hour <= 23
                    && minute <= 59
                    && second <= 59;
            }
            if (!validShape || !validRanges)
            {
                throw new FormatException($"invalid timestamp {value}; expected YYYY-MM-DDTHH:MM:SSZ");
            }
            return new TimestampValue(
                Number(text, 0, 4),
                (uint)Number(text, 5, 2),
                (uint)Number(text, 8, 2),
                (uint)Number(text, 11, 2),
                (uint)Number(text, 14, 2),
                (uint)Number(text, 17, 2),
                0);
        }

        private static bool IsDigits(string value, int start, int length)
        {
            for (int index = start; index < start + length; index++)
            {
                if (!char.IsAsciiDigit(value[index]))
                {
                    return false;
                }
            }
            return true;
        }

        private static int Number(string value, int start, int length)
        {
            return int.Parse(value.AsSpan(start, length), CultureInfo.InvariantCulture);
        }

        private static bool IsLeapYear(int year)
        {
            return year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        }

        private static int DaysInMonth(int year, int month)
        {
            return month switch
            {
                1 or 3 or 5 or 7 or 8 or 10 or 12 => 31,
                4 or 6 or 9 or 11 => 30,
                2 => IsLeapYear(year) ? 29 : 28,
                _ => 0,
            };
        }
    }
}
