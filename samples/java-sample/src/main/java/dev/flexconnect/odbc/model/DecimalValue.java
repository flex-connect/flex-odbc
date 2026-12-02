package dev.flexconnect.odbc.model;

/** An exact decimal: {@code unscaled * 10^-scale}. */
public record DecimalValue(long unscaled, int scale) {
}
