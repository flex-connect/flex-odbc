package dev.flexconnect.odbc.backend.seam;

import dev.flexconnect.odbc.model.DataPage;
import dev.flexconnect.odbc.model.ResultSchema;

/**
 * A direct-execution result: the descriptor and the first bounded page
 * (ADR 0018).
 *
 * @param schema the result descriptor
 * @param page the first bounded page
 */
public record QueryResult(ResultSchema schema, DataPage page) {
}
