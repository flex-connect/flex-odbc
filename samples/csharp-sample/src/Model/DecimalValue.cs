namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>An exact decimal: Unscaled * 10^-Scale, widened to 128 bits.</summary>
public sealed record DecimalValue(Int128 Unscaled, int Scale)
{
    /// <summary>The minimal two's-complement big-endian form; empty for zero.</summary>
    public byte[] ToUnscaledBe()
    {
        if (Unscaled == 0)
        {
            return [];
        }
        byte[] bytes = new byte[16];
        Int128 value = Unscaled;
        for (int index = 15; index >= 0; index--)
        {
            bytes[index] = (byte)(value & 0xFF);
            value >>= 8;
        }
        byte fill = Unscaled < 0 ? (byte)0xFF : (byte)0x00;
        int start = 0;
        while (start < bytes.Length - 1)
        {
            bool nextSign = (bytes[start + 1] & 0x80) != 0;
            if (bytes[start] == fill && nextSign == (fill == 0xFF))
            {
                start++;
            }
            else
            {
                break;
            }
        }
        return bytes[start..];
    }

    /// <summary>Decode a signed two's-complement big-endian value.</summary>
    public static Int128 FromUnscaledBe(byte[] bytes)
    {
        if (bytes.Length == 0)
        {
            return 0;
        }
        int start = 0;
        while (start + 1 < bytes.Length)
        {
            bool nextSign = (bytes[start + 1] & 0x80) != 0;
            if ((bytes[start] == 0x00 && !nextSign) || (bytes[start] == 0xFF && nextSign))
            {
                start++;
            }
            else
            {
                break;
            }
        }
        if (bytes.Length - start > 16)
        {
            throw new OverflowException("the decimal unscaled_be value is outside the 128-bit range");
        }
        Int128 value = (bytes[start] & 0x80) != 0 ? -1 : 0;
        for (int index = start; index < bytes.Length; index++)
        {
            value = (value << 8) | bytes[index];
        }
        return value;
    }
}
