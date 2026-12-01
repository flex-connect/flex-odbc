package dev.flexconnect.odbc.model;

import java.math.BigDecimal;

/** Exact money parsing and formatting with cents. */
public final class Money {
    private Money() {
    }

    public static long parseCents(String value) {
        String text = value.trim();
        long sign = 1;
        if (text.startsWith("-")) {
            sign = -1;
            text = text.substring(1);
        }
        int dot = text.indexOf('.');
        String whole = dot >= 0 ? text.substring(0, dot) : text;
        String fraction = dot >= 0 ? text.substring(dot + 1) : "";
        if (fraction.length() > 2) {
            throw new IllegalArgumentException("invalid money value " + value);
        }
        long wholeValue = whole.isEmpty() ? 0 : Long.parseLong(whole);
        long fractionValue = Long.parseLong((fraction + "00").substring(0, 2));
        return sign * Math.addExact(Math.multiplyExact(wholeValue, 100), fractionValue);
    }

    public static String formatCents(long cents) {
        return BigDecimal.valueOf(cents, 2).toPlainString();
    }
}
