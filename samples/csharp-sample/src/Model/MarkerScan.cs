using System.Collections.Generic;

namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// The <c>?</c> marker scan used by the starter's retained <c>prepare</c> and
/// <c>describe_param</c> handlers. It mirrors the host's <c>SQLNumParams</c>
/// scan: string literals, quoted and bracketed identifiers, and <c>--</c> /
/// nested <c>/* */</c> comments hide a marker, and an unterminated construct
/// swallows the rest of the text.
/// </summary>
public static class MarkerScan
{
    /// <summary>Indexes of the <c>?</c> markers in <paramref name="query"/>.</summary>
    public static IReadOnlyList<int> Positions(string query)
    {
        var positions = new List<int>();
        int index = 0;
        while (index < query.Length)
        {
            char character = query[index];
            switch (character)
            {
                case '\'':
                case '"':
                    index = SkipQuoted(query, index, character);
                    break;
                case '[':
                    index = SkipBracketed(query, index);
                    break;
                case '-' when index + 1 < query.Length && query[index + 1] == '-':
                    index = SkipLineComment(query, index);
                    break;
                case '/' when index + 1 < query.Length && query[index + 1] == '*':
                    index = SkipBlockComment(query, index);
                    break;
                case '?':
                    positions.Add(index);
                    index++;
                    break;
                default:
                    index++;
                    break;
            }
        }
        return positions;
    }

    /// <summary>
    /// The first index after a quoted string or identifier that opens at
    /// <paramref name="start"/>, honoring the doubled-delimiter escape.
    /// </summary>
    private static int SkipQuoted(string query, int start, char delimiter)
    {
        int index = start + 1;
        while (index < query.Length)
        {
            if (query[index] == delimiter)
            {
                if (index + 1 < query.Length && query[index + 1] == delimiter)
                {
                    index += 2;
                }
                else
                {
                    return index + 1;
                }
            }
            else
            {
                index++;
            }
        }
        return query.Length;
    }

    /// <summary>
    /// The first index after a bracketed identifier that opens at
    /// <paramref name="start"/>, honoring the <c>]]</c> escape.
    /// </summary>
    private static int SkipBracketed(string query, int start)
    {
        int index = start + 1;
        while (index < query.Length)
        {
            if (query[index] == ']')
            {
                if (index + 1 < query.Length && query[index + 1] == ']')
                {
                    index += 2;
                }
                else
                {
                    return index + 1;
                }
            }
            else
            {
                index++;
            }
        }
        return query.Length;
    }

    /// <summary>The index of the line break that ends a <c>--</c> comment, or the text's end.</summary>
    private static int SkipLineComment(string query, int start)
    {
        int index = start + 2;
        while (index < query.Length)
        {
            if (query[index] == '\n')
            {
                return index;
            }
            index++;
        }
        return query.Length;
    }

    /// <summary>The first index after a <c>/* */</c> comment, including nested ones.</summary>
    private static int SkipBlockComment(string query, int start)
    {
        int depth = 1;
        int index = start + 2;
        while (index < query.Length)
        {
            if (query[index] == '/' && index + 1 < query.Length && query[index + 1] == '*')
            {
                depth++;
                index += 2;
            }
            else if (query[index] == '*' && index + 1 < query.Length && query[index + 1] == '/')
            {
                depth--;
                index += 2;
                if (depth == 0)
                {
                    return index;
                }
            }
            else
            {
                index++;
            }
        }
        return query.Length;
    }
}
