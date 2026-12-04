using System;
using System.Collections.Generic;
using System.Globalization;
using System.Text;
using FlexConnect.Odbc.Proto;
using ProtoDecimalValue = FlexConnect.Odbc.Proto.DecimalValue;
using ProtoTimestampValue = FlexConnect.Odbc.Proto.TimestampValue;
using ProtoValue = FlexConnect.Odbc.Proto.Value;

namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>A rejected substitution with the SQLSTATE the sidecar reports.</summary>
    public sealed class ParameterSubstitutionException : Exception
    {
        public ParameterSubstitutionException(string sqlState, string message)
            : base(message)
        {
            SqlState = sqlState;
        }

        public string SqlState { get; }
    }

    /// <summary>
    /// Renders bound input parameters as SQL literals and replaces the `?`
    /// markers. The sample has no real parameter binding; the mock sidecar uses
    /// the same convention so the two stay interchangeable (ADR 0004).
    /// </summary>
    public static class ParameterSubstitution
    {
        /// <summary>
        /// Replace each `?` marker with the corresponding parameter's SQL
        /// literal. Markers are consumed in parameter-number order; every marker
        /// must have a binding and the numbers must be contiguous from 1,
        /// otherwise the request is `07001` (wrong number of parameters).
        /// </summary>
        public static string Substitute(string query, IReadOnlyList<Parameter>? parameters)
        {
            parameters ??= Array.Empty<Parameter>();
            int markers = 0;
            foreach (char character in query)
            {
                if (character == '?')
                {
                    markers++;
                }
            }
            if (markers != parameters.Count)
            {
                throw new ParameterSubstitutionException(
                    "07001",
                    string.Format(
                        CultureInfo.InvariantCulture,
                        "wrong number of parameters: {0} markers, {1} bound",
                        markers,
                        parameters.Count));
            }

            var substituted = new StringBuilder(query.Length);
            int next = 0;
            foreach (char character in query)
            {
                if (character != '?')
                {
                    substituted.Append(character);
                    continue;
                }
                Parameter parameter = parameters[next];
                if (parameter.Number != (uint)(next + 1))
                {
                    throw new ParameterSubstitutionException(
                        "07001",
                        string.Format(
                            CultureInfo.InvariantCulture,
                            "parameter {0} is out of order; expected {1}",
                            parameter.Number,
                            next + 1));
                }
                substituted.Append(Literal(parameter));
                next++;
            }
            return substituted.ToString();
        }

        private static string Literal(Parameter parameter)
        {
            Cell? cell = parameter.Value;
            if (cell is null)
            {
                throw new ParameterSubstitutionException("HY000", "a parameter has no value");
            }
            if (cell.Null)
            {
                return "NULL";
            }
            ProtoValue? value = cell.Value;
            if (value is null)
            {
                throw new ParameterSubstitutionException("HY000", "a non-NULL parameter has no value");
            }
            return value.KindCase switch
            {
                ProtoValue.KindOneofCase.Integer =>
                    value.Integer.ToString(CultureInfo.InvariantCulture),
                ProtoValue.KindOneofCase.DecimalValue => DecimalLiteral(value.DecimalValue),
                ProtoValue.KindOneofCase.DoubleValue =>
                    value.DoubleValue.ToString("R", CultureInfo.InvariantCulture),
                ProtoValue.KindOneofCase.Bit => value.Bit ? "1" : "0",
                ProtoValue.KindOneofCase.Text => TextLiteral(value.Text),
                ProtoValue.KindOneofCase.Timestamp => TimestampLiteral(value.Timestamp),
                ProtoValue.KindOneofCase.Binary => throw new ParameterSubstitutionException(
                    "HYC00",
                    "binary parameter literals are not modeled"),
                _ => throw new ParameterSubstitutionException(
                    "HY000",
                    "a non-NULL parameter has no value kind"),
            };
        }

        private static string TextLiteral(string text)
        {
            return "'" + text.Replace("'", "''", StringComparison.Ordinal) + "'";
        }

        private static string DecimalLiteral(ProtoDecimalValue decimalValue)
        {
            long unscaled = decimalValue.Unscaled;
            int scale = decimalValue.Scale < 0 ? 0 : decimalValue.Scale;
            string sign = unscaled < 0 ? "-" : string.Empty;
            string digits = unscaled.ToString(CultureInfo.InvariantCulture).TrimStart('-');
            if (scale == 0)
            {
                return sign + digits;
            }
            if (digits.Length <= scale)
            {
                digits = new string('0', scale + 1 - digits.Length) + digits;
            }
            int split = digits.Length - scale;
            return sign + digits[..split] + "." + digits[split..];
        }

        private static string TimestampLiteral(ProtoTimestampValue timestamp)
        {
            string fraction = timestamp.Nanosecond == 0
                ? string.Empty
                : "." + timestamp.Nanosecond.ToString("D9", CultureInfo.InvariantCulture);
            return string.Format(
                CultureInfo.InvariantCulture,
                "'{0:D4}-{1:D2}-{2:D2} {3:D2}:{4:D2}:{5:D2}{6}'",
                timestamp.Year,
                timestamp.Month,
                timestamp.Day,
                timestamp.Hour,
                timestamp.Minute,
                timestamp.Second,
                fraction);
        }
    }
}
