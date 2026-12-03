package dev.flexconnect.odbc.view;

import dev.flexconnect.odbc.proto.DescribeParamResponse;
import dev.flexconnect.odbc.proto.GetInfoResponse;
import dev.flexconnect.odbc.proto.HelloResponse;
import dev.flexconnect.odbc.proto.OperationResponse;
import dev.flexconnect.odbc.proto.Page;
import dev.flexconnect.odbc.proto.Response;
import dev.flexconnect.odbc.proto.Result;

/** Builds operation responses and response envelopes. */
public final class ResponseFactory {
    public static final int PROTOCOL_VERSION = 1;

    private ResponseFactory() {
    }

    public static OperationResponse success(long connectionId) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .build();
    }

    public static OperationResponse success(long connectionId, Result result, Page page) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .setResult(result)
            .setPage(page)
            .build();
    }

    public static OperationResponse successWithResult(long connectionId, Result result) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .setResult(result)
            .build();
    }

    public static OperationResponse successWithPage(long connectionId, Page page) {
        return OperationResponse.newBuilder()
            .setSuccess(true)
            .setConnectionId(connectionId)
            .setPage(page)
            .build();
    }

    public static OperationResponse failure(String sqlState, String message) {
        return OperationResponse.newBuilder()
            .setSuccess(false)
            .setSqlState(sqlState)
            .setErrorMessage(message)
            .build();
    }

    public static Response response(long requestId, OperationResponse operation) {
        return Response.newBuilder()
            .setProtocolVersion(PROTOCOL_VERSION)
            .setRequestId(requestId)
            .setOperation(operation)
            .build();
    }

    public static Response hello(long requestId, String implementation) {
        return Response.newBuilder()
            .setProtocolVersion(PROTOCOL_VERSION)
            .setRequestId(requestId)
            .setHello(HelloResponse.newBuilder()
                .setVersion(PROTOCOL_VERSION)
                .setImplementation(implementation))
            .build();
    }

    public static GetInfoResponse infoText(String text) {
        return GetInfoResponse.newBuilder()
            .setSuccess(true)
            .setText(text)
            .build();
    }

    public static GetInfoResponse infoFailure(String sqlState, String message) {
        return GetInfoResponse.newBuilder()
            .setSuccess(false)
            .setSqlState(sqlState)
            .setErrorMessage(message)
            .build();
    }

    public static Response getInfo(long requestId, GetInfoResponse info) {
        return Response.newBuilder()
            .setProtocolVersion(PROTOCOL_VERSION)
            .setRequestId(requestId)
            .setGetInfo(info)
            .build();
    }

    /**
     * The samples are CSV-backed and do not parse parameter markers, so
     * SQLDescribeParam always fails with HYC00.
     */
    public static DescribeParamResponse describeParamFailure(String sqlState, String message) {
        return DescribeParamResponse.newBuilder()
            .setSuccess(false)
            .setSqlState(sqlState)
            .setErrorMessage(message)
            .build();
    }

    public static Response describeParam(long requestId, DescribeParamResponse parameter) {
        return Response.newBuilder()
            .setProtocolVersion(PROTOCOL_VERSION)
            .setRequestId(requestId)
            .setDescribeParam(parameter)
            .build();
    }
}
