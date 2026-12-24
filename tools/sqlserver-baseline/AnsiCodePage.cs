using System.Text;

namespace SqlServerBaseline;

/// <summary>
/// The active ANSI code page used by the ANSI ODBC entrypoints. The Driver
/// Manager and drivers expect CP_ACP, not UTF-8 or Latin1. The application
/// manifest sets the process active code page to UTF-8 (65001), so
/// <see cref="System.Text.Encoding.GetEncoding(int)"/> with code page 0
/// resolves to UTF-8 for every ANSI scenario.
/// </summary>
internal static class AnsiCodePage
{
    private static readonly Encoding Active = Create();

    /// <summary>The process CP_ACP reported by the manifest-selected code page.</summary>
    internal static int CodePage => Active.CodePage;

    internal static byte[] Encode(string value)
    {
        return Active.GetBytes(value + "\0");
    }

    internal static string Decode(byte[] buffer, int length)
    {
        int count = Math.Clamp(length, 0, buffer.Length);
        int terminator = Array.IndexOf(buffer, (byte)0, 0, count);
        if (terminator >= 0)
        {
            count = terminator;
        }
        return Active.GetString(buffer, 0, count);
    }

    private static Encoding Create()
    {
        Encoding.RegisterProvider(CodePagesEncodingProvider.Instance);
        try
        {
            return Encoding.GetEncoding(0);
        }
        catch (ArgumentException)
        {
            return Encoding.Latin1;
        }
    }
}
