package dev.flexconnect.odbc.model;

/** Exact decimal parsing at a fixed scale. */
public final class Money {
    private Money() {
    }

    public static DecimalValue parseDecimal(String value, int scale) {
        if (scale < 0) {
            throw new IllegalArgumentException("invalid decimal scale " + scale);
        }
        String text = value.trim();
        long sign = 1;
        if (text.startsWith("-")) {
            sign = -1;
            text = text.substring(1);
        }
        int dot = text.indexOf('.');
        String whole = dot >= 0 ? text.substring(0, dot) : text;
        String fraction = dot >= 0 ? text.substring(dot + 1) : "";
        if (fraction.length() > scale) {
            throw new IllegalArgumentException("invalid decimal value " + value);
        }
        long wholeValue = whole.isEmpty() ? 0 : Long.parseLong(whole);
        String padded = fraction + "0".repeat(scale - fraction.length());
        long fractionValue = padded.isEmpty() ? 0 : Long.parseLong(padded);
        long factor = 1;
        for (int index = 0; index < scale; index++) {
            factor = Math.multiplyExact(factor, 10);
        }
        long unscaled = Math.multiplyExact(
            sign, Math.addExact(Math.multiplyExact(wholeValue, factor), fractionValue));
        return new DecimalValue(unscaled, scale);
    }
}
