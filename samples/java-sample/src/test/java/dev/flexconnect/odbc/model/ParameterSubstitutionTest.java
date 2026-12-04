package dev.flexconnect.odbc.model;

import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.Value;
import org.junit.jupiter.api.Test;

import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertThrows;

class ParameterSubstitutionTest {
    private static Parameter integerParameter(int number, long integer) {
        return Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(4)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(integer)))
            .build();
    }

    private static Parameter textParameter(int number, String text) {
        return Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(12)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setText(text)))
            .build();
    }

    @Test
    void substitutesMarkersInOrder() {
        String query = ParameterSubstitution.substitute(
            "select * from t where id = ? and name = ?",
            List.of(integerParameter(1, 3), textParameter(2, "O'Brien")));

        assertEquals("select * from t where id = 3 and name = 'O''Brien'", query);
    }

    @Test
    void nullCellBecomesTheNullLiteral() {
        Parameter parameter = Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(4)
            .setValue(Cell.newBuilder().setNull(true))
            .build();

        assertEquals("select NULL", ParameterSubstitution.substitute("select ?", List.of(parameter)));
    }

    @Test
    void decimalAndTimestampValuesRenderAsLiterals() {
        Parameter decimal = Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(3)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setDecimalValue(
                    dev.flexconnect.odbc.proto.DecimalValue.newBuilder()
                        .setUnscaled(-12300)
                        .setScale(2))))
            .build();
        Parameter timestamp = Parameter.newBuilder()
            .setNumber(2)
            .setSqlType(93)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setTimestamp(
                    dev.flexconnect.odbc.proto.TimestampValue.newBuilder()
                        .setYear(2024)
                        .setMonth(2)
                        .setDay(29)
                        .setHour(10)
                        .setMinute(30)
                        .setSecond(5)
                        .setNanosecond(0))))
            .build();

        assertEquals(
            "select -123.00, '2024-02-29 10:30:05'",
            ParameterSubstitution.substitute("select ?, ?", List.of(decimal, timestamp)));
    }

    @Test
    void countOrNumberMismatchIs07002() {
        ParameterSubstitutionException count = assertThrows(
            ParameterSubstitutionException.class,
            () -> ParameterSubstitution.substitute(
                "select ?, ?", List.of(integerParameter(1, 1))));
        assertEquals("07002", count.getSqlState());

        ParameterSubstitutionException number = assertThrows(
            ParameterSubstitutionException.class,
            () -> ParameterSubstitution.substitute(
                "select ?", List.of(integerParameter(2, 1))));
        assertEquals("07002", number.getSqlState());
        assertEquals("parameter 2 is out of order; expected 1", number.getMessage());
    }

    @Test
    void quotedAndCommentedMarkersAreLiterals() {
        assertEquals(
            "select 3, '?', \"?\", [?], 1 -- ?\n, /* ? */ 2",
            ParameterSubstitution.substitute(
                "select ?, '?', \"?\", [?], 1 -- ?\n, /* ? */ 2",
                List.of(integerParameter(1, 3))));
    }
}
