namespace FlexOdbc.Sidecar.CSharp.Model
{
    /// <summary>Rows per page unless the caller asks for a smaller non-zero page.</summary>
    public static class PagePolicy
    {
        public const int PageRows = 2;

        public static int PageSize(uint maxRows)
        {
            return maxRows != 0 && maxRows < (uint)PageRows ? (int)maxRows : PageRows;
        }
    }
}
