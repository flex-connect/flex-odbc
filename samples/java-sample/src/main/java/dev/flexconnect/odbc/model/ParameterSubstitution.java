package dev.flexconnect.odbc.model;

import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.Value;
import java.util.List;
import java.util.Locale;

/**
 * Renders bound input parameters as SQL literals and replaces the {@code ?}
 * markers. The sample has no real parameter binding; the mock sidecar uses the
 * same convention so the two stay interchangeable (ADR 0004).
 */
public final class ParameterSubstitution {
    private ParameterSubstitution() {
    }

    /**
     * Replace each {@code ?} marker with the corresponding parameter's SQL
     * literal. Markers are consumed in parameter-number order; every marker
     * must have a binding and the numbers must be contiguous from 1, otherwise
     * the request is {@code 07001} (wrong number of parameters).
     */
    public static String substitute(String query, List<Parameter> parameters) {
        List<Parameter> bound = parameters == null ? List.of() : parameters;
        int markers = 0;
        for (int i = 0; i < query.length(); i++) {
            if (query.charAt(i) == '?') {
                markers++;
            }
        }
        if (markers != bound.size()) {
            throw new ParameterSubstitutionException(
                "07001",
                String.format(
                    Locale.ROOT,
                    "wrong number of parameters: %d markers, %d bound",
                    markers,
                    bound.size()));
        }

        StringBuilder substituted = new StringBuilder(query.length());
        int next = 0;
        for (int i = 0; i < query.length(); i++) {
            char character = query.charAt(i);
            if (character != '?') {
                substituted.append(character);
                continue;
            }
            Parameter parameter = bound.get(next);
            if (parameter.getNumber() != next + 1) {
                throw new ParameterSubstitutionException(
                    "07001",
                    String.format(
                        Locale.ROOT,
                        "parameter %d is out of order; expected %d",
                        parameter.getNumber(),
                        next + 1));
            }
            substituted.append(literal(parameter));
            next++;
        }
        return substituted.toString();
    }

    private static String literal(Parameter parameter) {
        if (!parameter.hasValue()) {
            throw new ParameterSubstitutionException("HY000", "a parameter has no value");
        }
        Cell cell = parameter.getValue();
        if (cell.getNull()) {
            return "NULL";
        }
        if (!cell.hasValue()) {
            throw new ParameterSubstitutionException(
                "HY000", "a non-NULL parameter has no value");
        }
        Value value = cell.getValue();
        switch (value.getKindCase()) {
            case INTEGER:
                return Long.toString(value.getInteger());
            case DECIMAL_VALUE:
                return decimalLiteral(value.getDecimalValue());
            case DOUBLE_VALUE:
                return Double.toString(value.getDoubleValue());
            case BIT:
                return value.getBit() ? "1" : "0";
            case TEXT:
                return textLiteral(value.getText());
            case TIMESTAMP:
                return timestampLiteral(value.getTimestamp());
            case BINARY:
                throw new ParameterSubstitutionException(
                    "HYC00", "binary parameter literals are not modeled");
            default:
                throw new ParameterSubstitutionException(
                    "HY000", "a non-NULL parameter has no value kind");
        }
    }

    private static String textLiteral(String text) {
        return "'" + text.replace("'", "''") + "'";
    }

    private static String decimalLiteral(dev.flexconnect.odbc.proto.DecimalValue value) {
        long unscaled = value.getUnscaled();
        int scale = Math.max(value.getScale(), 0);
        String sign = unscaled < 0 ? "-" : "";
        String digits = Long.toString(unscaled);
        if (digits.startsWith("-")) {
            digits = digits.substring(1);
        }
        if (scale == 0) {
            return sign + digits;
        }
        if (digits.length() <= scale) {
            digits = "0".repeat(scale + 1 - digits.length()) + digits;
        }
        int split = digits.length() - scale;
        return sign + digits.substring(0, split) + "." + digits.substring(split);
    }

    private static String timestampLiteral(dev.flexconnect.odbc.proto.TimestampValue value) {
        String fraction = value.getNanosecond() == 0
            ? ""
            : String.format(Locale.ROOT, ".%09d", value.getNanosecond());
        return String.format(
            Locale.ROOT,
            "'%04d-%02d-%02d %02d:%02d:%02d%s'",
            value.getYear(),
            value.getMonth(),
            value.getDay(),
            value.getHour(),
            value.getMinute(),
            value.getSecond(),
            fraction);
    }
}
