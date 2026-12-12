using System;
using System.Collections.Generic;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;
using Xunit;
using ProtoDecimalValue = FlexConnect.Odbc.Proto.DecimalValue;
using ProtoTimestampValue = FlexConnect.Odbc.Proto.TimestampValue;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class ParameterSubstitutionTests
{
    private static Parameter IntegerParameter(uint number, long integer)
    {
        return new Parameter
        {
            Number = number,
            SqlType = 4,
            Value = new Cell { Null = false, Value = new Value { Integer = integer } },
        };
    }

    private static Parameter TextParameter(uint number, string text)
    {
        return new Parameter
        {
            Number = number,
            SqlType = 12,
            Value = new Cell { Null = false, Value = new Value { Text = text } },
        };
    }

    [Fact]
    public void SubstitutesMarkersInOrder()
    {
        Parameter[] parameters =
        {
            IntegerParameter(1, 3),
            TextParameter(2, "O'Brien"),
        };

        string query = ParameterSubstitution.Substitute(
            "select * from t where id = ? and name = ?",
            parameters);

        Assert.Equal("select * from t where id = 3 and name = 'O''Brien'", query);
    }

    [Fact]
    public void ANullCellBecomesTheNullLiteral()
    {
        Parameter[] parameters =
        {
            new Parameter
            {
                Number = 1,
                SqlType = 4,
                Value = new Cell { Null = true },
            },
        };

        Assert.Equal("select NULL", ParameterSubstitution.Substitute("select ?", parameters));
    }

    [Fact]
    public void DecimalAndTimestampValuesRenderAsLiterals()
    {
        Parameter[] parameters =
        {
            new Parameter
            {
                Number = 1,
                SqlType = 3,
                Value = new Cell
                {
                    Null = false,
                    Value = new Value
                    {
                        DecimalValue = new ProtoDecimalValue
                        {
                            Unscaled = -12_300,
                            Scale = 2,
                        },
                    },
                },
            },
            new Parameter
            {
                Number = 2,
                SqlType = 93,
                Value = new Cell
                {
                    Null = false,
                    Value = new Value
                    {
                        Timestamp = new ProtoTimestampValue
                        {
                            Year = 2024,
                            Month = 2,
                            Day = 29,
                            Hour = 10,
                            Minute = 30,
                            Second = 5,
                            Nanosecond = 0,
                        },
                    },
                },
            },
        };

        Assert.Equal(
            "select -123.00, '2024-02-29 10:30:05'",
            ParameterSubstitution.Substitute("select ?, ?", parameters));
    }

    [Fact]
    public void ACountOrNumberMismatchIs07002()
    {
        Parameter[] parameters = { IntegerParameter(1, 1) };

        ParameterSubstitutionException count = Assert.Throws<ParameterSubstitutionException>(
            () => ParameterSubstitution.Substitute("select ?, ?", parameters));
        Assert.Equal("07002", count.SqlState);

        ParameterSubstitutionException number = Assert.Throws<ParameterSubstitutionException>(
            () => ParameterSubstitution.Substitute("select ?", new[] { IntegerParameter(2, 1) }));
        Assert.Equal("07002", number.SqlState);
        Assert.Equal("parameter 2 is out of order; expected 1", number.Message);
    }

    private static Parameter OutputParameter(uint number, int sqlType, int inputOutputType)
    {
        return new Parameter
        {
            Number = number,
            SqlType = sqlType,
            InputOutputType = inputOutputType,
        };
    }

    [Fact]
    public void OutputRecordsAreOrderedAndDeterministic()
    {
        Parameter[] parameters =
        {
            OutputParameter(2, 12, 4),
            IntegerParameter(1, 3),
            OutputParameter(3, 4, 2),
        };

        IReadOnlyList<OutputParameter> outputs = ParameterSubstitution.OutputParameters(
            "select ?, ?",
            parameters);

        Assert.Equal(2, outputs.Count);
        Assert.Equal(2u, outputs[0].Number);
        Assert.Equal("output-2", outputs[0].Value.Value.Text);
        Assert.Equal(3u, outputs[1].Number);
        Assert.Equal(43L, outputs[1].Value.Value.Integer);
    }

    [Fact]
    public void OutputOnlyBindingsDoNotTakePartInSubstitution()
    {
        Parameter[] parameters = { IntegerParameter(1, 3), OutputParameter(2, 12, 4) };

        Assert.Equal(
            "select 3",
            ParameterSubstitution.Substitute("select ?", parameters));
    }

    [Fact]
    public void OutputNullMakesEveryOutputANullCellAndUnknownTypesAreOmitted()
    {
        Parameter[] parameters =
        {
            OutputParameter(1, 12, 4),
            OutputParameter(2, 99, 4),
        };

        IReadOnlyList<OutputParameter> nulls = ParameterSubstitution.OutputParameters(
            "select 1 -- OUTPUT_NULL",
            parameters);
        Assert.Equal(2, nulls.Count);
        Assert.All(nulls, output =>
        {
            Assert.True(output.Value.Null);
            Assert.Null(output.Value.Value);
        });

        IReadOnlyList<OutputParameter> outputs = ParameterSubstitution.OutputParameters(
            "select 1",
            parameters);
        OutputParameter single = Assert.Single(outputs);
        Assert.Equal(1u, single.Number);
    }

    [Fact]
    public void QuotedAndCommentedMarkersAreLiterals()
    {
        Parameter[] parameters = { IntegerParameter(1, 3) };

        Assert.Equal(
            "select 3, '?', \"?\", [?], 1 -- ?\n, /* ? */ 2",
            ParameterSubstitution.Substitute(
                "select ?, '?', \"?\", [?], 1 -- ?\n, /* ? */ 2",
                parameters));
    }
}
