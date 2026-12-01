using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;

namespace FlexOdbc.Sidecar.CSharp.Data
{
    /// <summary>
    /// Reads simple comma-separated files: blank and <c>#</c> lines are skipped,
    /// the first content line is the header, and every data line must have the
    /// expected field count.
    /// </summary>
    public static class CsvReader
    {
        public static List<CsvRow> Read(string directory, string file, string[] expectedHeader)
        {
            string path = Path.Combine(directory, file);
            string[] lines;
            try
            {
                lines = File.ReadAllLines(path);
            }
            catch (Exception ex)
            {
                throw new InvalidOperationException($"{path}: {ex.Message}");
            }

            var rows = new List<CsvRow>();
            bool headerSeen = false;
            for (int index = 0; index < lines.Length; index++)
            {
                int lineNumber = index + 1;
                string line = lines[index].Trim();
                if (line.Length == 0 || line.StartsWith("#", StringComparison.Ordinal))
                {
                    continue;
                }
                string[] fields = line.Split(',').Select(field => field.Trim()).ToArray();
                if (!headerSeen)
                {
                    if (!fields.SequenceEqual(expectedHeader))
                    {
                        throw new InvalidOperationException(
                            $"{path}:{lineNumber}: unexpected header [{string.Join(",", fields)}]");
                    }
                    headerSeen = true;
                    continue;
                }
                if (fields.Length != expectedHeader.Length)
                {
                    throw new InvalidOperationException(
                        $"{path}:{lineNumber}: expected {expectedHeader.Length} fields, got {fields.Length}");
                }
                rows.Add(new CsvRow(lineNumber, fields));
            }

            if (!headerSeen)
            {
                throw new InvalidOperationException($"{path}: missing header");
            }
            return rows;
        }
    }
}
