using FlexOdbc.Sidecar.CSharp.Model;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class MarkerScanTests
{
    /// <summary>
    /// Mirror the host's <c>SQLNumParams</c> scan
    /// (<c>sdk/src/odbc/parameters.rs</c>): string literals, quoted
    /// identifiers, and comments hide a marker, while brackets are ordinary
    /// text.
    /// </summary>
    [Fact]
    public void MarkerScanMatchesTheHost()
    {
        // One outside the line comment and the nested block comment.
        Assert.Single(MarkerScan.Positions(
            "select ? -- and a ?\nfrom t /* ? /* nested ? */ ? */"));

        // Doubled delimiters escape and brackets do not hide a marker.
        Assert.Equal(
            2,
            MarkerScan.Positions(
                "select 'it''s ?' , \"a\"\"?\" , [a]]?] , ?").Count);
        Assert.Single(MarkerScan.Positions(
            "select '?' as marker, \"?\" as quoted, [?] as bracketed"));

        // An unterminated construct swallows the rest of the text, except a
        // bare bracket which is ordinary text.
        Assert.Empty(MarkerScan.Positions("select /* unterminated ?"));
        Assert.Empty(MarkerScan.Positions("select 'unterminated ?"));
        Assert.Single(MarkerScan.Positions("select [unterminated ?"));
        Assert.Empty(MarkerScan.Positions("select \"unterminated ?"));

        // Plain markers each count, and a marker-free statement has none.
        Assert.Equal(
            2,
            MarkerScan.Positions(
                "select * from customers where name = ? and id = ?").Count);
        Assert.Single(MarkerScan.Positions("?"));
        Assert.Single(MarkerScan.Positions("a=?b"));
        Assert.Empty(MarkerScan.Positions("select 1"));
    }

    [Fact]
    public void PositionsAreTheMarkerIndexes()
    {
        Assert.Equal(new[] { 7, 20 }, MarkerScan.Positions("select ? where id = ?"));
    }
}
