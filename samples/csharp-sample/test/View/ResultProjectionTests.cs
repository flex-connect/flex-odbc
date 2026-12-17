using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.View;
using ModelDataCell = FlexOdbc.Sidecar.CSharp.Model.DataCell;
using ModelDateValue = FlexOdbc.Sidecar.CSharp.Model.DateValue;
using ModelDecimalValue = FlexOdbc.Sidecar.CSharp.Model.DecimalValue;
using ModelTimeValue = FlexOdbc.Sidecar.CSharp.Model.TimeValue;
using Xunit;

namespace FlexOdbc.Sidecar.CSharp.Tests;

public class ResultProjectionTests
{
    [Fact]
    public void DateAndTimeCellsProjectToTheirWireVariants()
    {
        var dateCell = ResultProjection.ToCell(
            ModelDataCell.FromDate(new ModelDateValue(2023, 1, 15)));
        Assert.False(dateCell.Null);
        Assert.Equal(Value.KindOneofCase.Date, dateCell.Value.KindCase);
        Assert.Equal(2023, dateCell.Value.Date.Year);
        Assert.Equal(1u, dateCell.Value.Date.Month);
        Assert.Equal(15u, dateCell.Value.Date.Day);

        var timeCell = ResultProjection.ToCell(
            ModelDataCell.FromTime(new ModelTimeValue(10, 30, 0, 123_456_700)));
        Assert.False(timeCell.Null);
        Assert.Equal(Value.KindOneofCase.Time, timeCell.Value.KindCase);
        Assert.Equal(10u, timeCell.Value.Time.Hour);
        Assert.Equal(30u, timeCell.Value.Time.Minute);
        Assert.Equal(0u, timeCell.Value.Time.Second);
        Assert.Equal(123_456_700u, timeCell.Value.Time.Nanosecond);
    }

    [Fact]
    public void DateAndTimeWireValuesRoundTripThroughTheModel()
    {
        var date = ResultProjection.ToDataCell(ResultProjection.ToCell(
            ModelDataCell.FromDate(new ModelDateValue(2023, 1, 15))));
        Assert.Equal(ModelDataCell.FromDate(new ModelDateValue(2023, 1, 15)), date);

        var time = ResultProjection.ToDataCell(ResultProjection.ToCell(
            ModelDataCell.FromTime(new ModelTimeValue(10, 30, 0, 123_456_700))));
        Assert.Equal(
            ModelDataCell.FromTime(new ModelTimeValue(10, 30, 0, 123_456_700)),
            time);
    }

    [Fact]
    public void AThirtyEightDigitDecimalRoundTripsThroughTheWireForm()
    {
        Int128 wide = Int128.Parse("99999999999999999999999999999999999999");
        var cell = ResultProjection.ToCell(
            ModelDataCell.FromDecimal(new ModelDecimalValue(wide, 0)));
        Assert.Equal(Value.KindOneofCase.DecimalValue, cell.Value.KindCase);
        Assert.False(
            cell.Value.DecimalValue.UnscaledBe.IsEmpty,
            "a value beyond 64 bits carries the wide unscaled_be form");

        var back = ResultProjection.ToDataCell(cell);
        Assert.Equal(
            ModelDataCell.FromDecimal(new ModelDecimalValue(wide, 0)),
            back);
    }
}
