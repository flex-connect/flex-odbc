package dev.flexconnect.odbc.view;

import com.google.protobuf.ByteString;
import dev.flexconnect.odbc.model.ColumnSpec;
import dev.flexconnect.odbc.model.DataCell;
import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.DataRow;
import dev.flexconnect.odbc.model.ResultSchema;
import dev.flexconnect.odbc.proto.Cell;
import dev.flexconnect.odbc.proto.Column;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Result;
import dev.flexconnect.odbc.proto.Row;
import java.nio.charset.StandardCharsets;

/** Projects the domain model onto the protobuf result/page messages. */
public final class ResultProjection {
    private ResultProjection() {
    }

    public static Column toColumn(ColumnSpec spec) {
        return Column.newBuilder()
            .setName(spec.name())
            .setTypeCode(spec.typeCode())
            .setColumnSize(spec.columnSize())
            .setDecimalDigits(spec.decimalDigits())
            .setNullable(spec.nullable())
            .build();
    }

    public static Result toResult(ResultSchema schema) {
        Result.Builder result = Result.newBuilder();
        for (ColumnSpec spec : schema.columns()) {
            result.addColumns(toColumn(spec));
        }
        return result.build();
    }

    public static Cell toCell(DataCell cell) {
        if (cell.isNull()) {
            return Cell.newBuilder().setNull(true).build();
        }
        byte[] bytes = cell.text().getBytes(StandardCharsets.UTF_8);
        return Cell.newBuilder()
            .setNull(false)
            .setIndicator(bytes.length)
            .setValue(ByteString.copyFrom(bytes))
            .build();
    }

    public static Row toRow(DataRow row) {
        Row.Builder projected = Row.newBuilder();
        for (DataCell cell : row.cells()) {
            projected.addCells(toCell(cell));
        }
        return projected.build();
    }

    public static Page toPage(DataPage page) {
        Page.Builder projected = Page.newBuilder().setHasMore(page.hasMore());
        for (DataRow row : page.rows()) {
            projected.addRows(toRow(row));
        }
        return projected.build();
    }
}
