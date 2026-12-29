package dev.flexconnect.odbc.model;

import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.OutputParameter;
import dev.flexconnect.odbc.proto.Parameter;
import dev.flexconnect.odbc.proto.Value;
import org.junit.jupiter.api.Test;

import java.util.List;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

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

    private static Parameter outputParameter(int number, int sqlType, int inputOutputType) {
        return Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(sqlType)
            .setInputOutputType(inputOutputType)
            .build();
    }

    private static Parameter inputOutputParameter(int number, int sqlType, long integer) {
        return Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(sqlType)
            .setInputOutputType(2)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(integer)))
            .build();
    }

    @Test
    void outputOnlyBindingLeavesItsMarkerAsQuestionMark() {
        assertEquals(
            "{call usp_parameter_echo(3, ?)}",
            ParameterSubstitution.substitute(
                "{call usp_parameter_echo(?, ?)}",
                List.of(integerParameter(1, 3), outputParameter(2, 4, 4))));
    }

    @Test
    void inputOutputBindingSubstitutesItsMarker() {
        assertEquals(
            "{call usp_parameter_echo(3, 0)}",
            ParameterSubstitution.substitute(
                "{call usp_parameter_echo(?, ?)}",
                List.of(integerParameter(1, 3), inputOutputParameter(2, 4, 0))));
    }

    @Test
    void echoProcedureReturnsInputPlusOneInOutputParameterTwo() {
        List<OutputParameter> outputOnly = ParameterSubstitution.outputParameters(
            "{call usp_parameter_echo(?, ?)}",
            List.of(integerParameter(1, 3), outputParameter(2, 4, 4)));
        assertEquals(1, outputOnly.size());
        assertEquals(2, outputOnly.get(0).getNumber());
        assertEquals(4L, outputOnly.get(0).getValue().getValue().getInteger());

        List<OutputParameter> inputOutput = ParameterSubstitution.outputParameters(
            "{call usp_parameter_echo(?, ?)}",
            List.of(integerParameter(1, 3), inputOutputParameter(2, 4, 0)));
        assertEquals(1, inputOutput.size());
        assertEquals(2, inputOutput.get(0).getNumber());
        assertEquals(4L, inputOutput.get(0).getValue().getValue().getInteger());
    }

    @Test
    void echoProcedureSetupDdlIgnoresLeftoverBindings() {
        String create = "create procedure dbo.usp_parameter_echo @in int, @out int output as"
            + " begin set nocount on; set @out = @in + 1; end";
        assertEquals(
            create,
            ParameterSubstitution.substitute(
                create,
                List.of(integerParameter(1, 3), outputParameter(2, 4, 4))));
        assertEquals(
            "drop procedure dbo.usp_parameter_echo",
            ParameterSubstitution.substitute(
                "drop procedure dbo.usp_parameter_echo",
                List.of(integerParameter(1, 3), outputParameter(2, 4, 4))));
    }

    @Test
    void outputRecordsAreOrderedAndDeterministic() {
        List<OutputParameter> outputs = ParameterSubstitution.outputParameters(
            "select ?, ?",
            List.of(
                outputParameter(2, 12, 4),
                integerParameter(1, 3),
                outputParameter(3, 4, 2)));

        assertEquals(2, outputs.size());
        assertEquals(2, outputs.get(0).getNumber());
        assertEquals("output-2", outputs.get(0).getValue().getValue().getText());
        assertEquals(3, outputs.get(1).getNumber());
        assertEquals(43L, outputs.get(1).getValue().getValue().getInteger());
    }

    @Test
    void outputOnlyBindingsDoNotTakePartInSubstitution() {
        assertEquals(
            "select 3",
            ParameterSubstitution.substitute(
                "select ?", List.of(integerParameter(1, 3), outputParameter(2, 12, 4))));
    }

    @Test
    void outputNullMakesEveryOutputANullCellAndUnknownTypesAreOmitted() {
        List<Parameter> parameters = List.of(
            outputParameter(1, 12, 4),
            outputParameter(2, 99, 4));

        List<OutputParameter> nulls = ParameterSubstitution.outputParameters(
            "select 1 -- OUTPUT_NULL", parameters);
        assertEquals(2, nulls.size());
        for (OutputParameter output : nulls) {
            assertTrue(output.getValue().getNull());
            assertFalse(output.getValue().hasValue());
        }

        List<OutputParameter> outputs = ParameterSubstitution.outputParameters(
            "select 1", parameters);
        assertEquals(1, outputs.size());
        assertEquals(1, outputs.get(0).getNumber());
    }

    @Test
    void quotedAndCommentedMarkersAreLiterals() {
        assertEquals(
            "select 3, '?', \"?\", [x], 1 -- ?\n, /* ? */ 2",
            ParameterSubstitution.substitute(
                "select ?, '?', \"?\", [x], 1 -- ?\n, /* ? */ 2",
                List.of(integerParameter(1, 3))));
    }

    @Test
    void bracketedQuestionMarkIsAMarker() {
        assertEquals(
            List.of(8),
            ParameterSubstitution.markerPositions("select [?]"));
        assertEquals(
            "select [3]",
            ParameterSubstitution.substitute(
                "select [?]", List.of(integerParameter(1, 3))));
    }

    private static Parameter arrayIntegerParameter(int number, long... values) {
        Parameter.Builder builder = Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(4);
        for (long value : values) {
            builder.addValues(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(value)));
        }
        return builder.build();
    }

    private static Parameter arrayTextParameter(int number, String... values) {
        Parameter.Builder builder = Parameter.newBuilder()
            .setNumber(number)
            .setSqlType(12);
        for (String value : values) {
            builder.addValues(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setText(value)));
        }
        return builder.build();
    }

    @Test
    void parameterArraySubstitutesEachSet() {
        List<Parameter> parameters = List.of(arrayIntegerParameter(1, 1, 2, 3));
        String query = "select name from customers where customer_id = ?";

        assertEquals(
            "select name from customers where customer_id = 1",
            ParameterSubstitution.substituteSet(query, parameters, 0));
        assertEquals(
            "select name from customers where customer_id = 2",
            ParameterSubstitution.substituteSet(query, parameters, 1));
        assertEquals(
            "select name from customers where customer_id = 3",
            ParameterSubstitution.substituteSet(query, parameters, 2));
        assertEquals(3, ParameterSubstitution.validateParameterArray(parameters, true));
        assertEquals(
            1L,
            ParameterSubstitution.setParameters(parameters, 0).get(0)
                .getValue().getValue().getInteger());
        assertEquals(
            2L,
            ParameterSubstitution.setParameters(parameters, 1).get(0)
                .getValue().getValue().getInteger());
        assertEquals(
            3L,
            ParameterSubstitution.setParameters(parameters, 2).get(0)
                .getValue().getValue().getInteger());
    }

    @Test
    void parameterArrayRejectsMalformedRequestsWithHy000() {
        Parameter both = Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(4)
            .setValue(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(1)))
            .addValues(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(2)))
            .build();
        assertEquals(
            "HY000",
            assertThrows(
                ParameterSubstitutionException.class,
                () -> ParameterSubstitution.validateParameterArray(List.of(both), true))
                .getSqlState());

        assertEquals(
            "HY000",
            assertThrows(
                ParameterSubstitutionException.class,
                () -> ParameterSubstitution.validateParameterArray(
                    List.of(arrayIntegerParameter(1, 1, 2)), false))
                .getSqlState());

        assertEquals(
            "HY000",
            assertThrows(
                ParameterSubstitutionException.class,
                () -> ParameterSubstitution.validateParameterArray(
                    List.of(arrayIntegerParameter(1, 1, 2), arrayTextParameter(2, "a")),
                    true))
                .getSqlState());

        Parameter outputWithValues = Parameter.newBuilder()
            .setNumber(2)
            .setSqlType(4)
            .setInputOutputType(4)
            .addValues(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(1)))
            .build();
        assertEquals(
            "HY000",
            assertThrows(
                ParameterSubstitutionException.class,
                () -> ParameterSubstitution.validateParameterArray(
                    List.of(arrayIntegerParameter(1, 1), outputWithValues), true))
                .getSqlState());

        Parameter empty = Parameter.newBuilder()
            .setNumber(1)
            .setSqlType(4)
            .build();
        assertEquals(
            "HY000",
            assertThrows(
                ParameterSubstitutionException.class,
                () -> ParameterSubstitution.validateParameterArray(List.of(empty), true))
                .getSqlState());
    }

    @Test
    void parameterArrayCountMismatchIs07002() {
        ParameterSubstitutionException mismatch = assertThrows(
            ParameterSubstitutionException.class,
            () -> ParameterSubstitution.validateArrayMarkerCount(
                "select ?, ?", List.of(arrayIntegerParameter(1, 1, 2, 3))));
        assertEquals("07002", mismatch.getSqlState());

        // The count is per parameter number, not per set.
        ParameterSubstitution.validateArrayMarkerCount(
            "select ?, ?",
            List.of(arrayIntegerParameter(1, 1, 2, 3), arrayIntegerParameter(2, 4, 5, 6)));
        ParameterSubstitution.validateArrayMarkerCount(
            "select ?", List.of(arrayIntegerParameter(1, 1, 2, 3)));
    }

    @Test
    void parameterArrayOutputParametersArePerSet() {
        String query = "{call usp_parameter_echo(?, ?)}";
        List<Parameter> outputOnly = List.of(
            arrayIntegerParameter(1, 3, 5),
            outputParameter(2, 4, 4));
        List<OutputParameter> first =
            ParameterSubstitution.outputParametersForSet(query, outputOnly, 0);
        assertEquals(1, first.size());
        assertEquals(2, first.get(0).getNumber());
        assertEquals(4L, first.get(0).getValue().getValue().getInteger());
        List<OutputParameter> second =
            ParameterSubstitution.outputParametersForSet(query, outputOnly, 1);
        assertEquals(1, second.size());
        assertEquals(2, second.get(0).getNumber());
        assertEquals(6L, second.get(0).getValue().getValue().getInteger());

        Parameter inputOutput = Parameter.newBuilder()
            .setNumber(2)
            .setSqlType(4)
            .setInputOutputType(2)
            .addValues(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(0)))
            .addValues(Cell.newBuilder()
                .setNull(false)
                .setValue(Value.newBuilder().setInteger(0)))
            .build();
        List<Parameter> inputOutputParameters = List.of(
            arrayIntegerParameter(1, 3, 5), inputOutput);
        assertEquals(
            4L,
            ParameterSubstitution.outputParametersForSet(query, inputOutputParameters, 0)
                .get(0).getValue().getValue().getInteger());
        assertEquals(
            6L,
            ParameterSubstitution.outputParametersForSet(query, inputOutputParameters, 1)
                .get(0).getValue().getValue().getInteger());
    }
}
