namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>Collapses whitespace and lowercases so fixture queries match by shape.</summary>
    public static class QueryNormalizer
    {
        public static string Normalize(string query)
        {
            string[] parts = query
                .Trim()
                .Split((char[]?)null, System.StringSplitOptions.RemoveEmptyEntries);
            return string.Join(" ", parts).ToLowerInvariant();
        }
    }
}
