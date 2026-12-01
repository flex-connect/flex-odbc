using System.Text;

namespace SqlServerBaseline;

/// <summary>
/// The active ANSI code page used by the ANSI ODBC entrypoints. The Driver
/// Manager and drivers expect CP_ACP, not UTF-8 or Latin1.
/// </summary>
internal static class AnsiCodePage
{
    private static readonly Encoding Active = Create();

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
