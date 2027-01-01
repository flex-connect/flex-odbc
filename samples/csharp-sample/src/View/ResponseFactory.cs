using System.Collections.Generic;
using FlexConnect.Odbc.Proto;

namespace FlexOdbc.Sidecar.CSharp.View;

/// <summary>Builds operation responses and response envelopes.</summary>
public static class ResponseFactory
{
    public const uint ProtocolVersion = 1;

    /// <summary>
    /// The #530 classifier's sidecar-attributed calls the reduced starter
    /// declines. Defined once here and used by every <c>HelloResponse</c>; the
    /// list must never name a host-local or host-pre-round-trip call.
    /// </summary>
    public static IReadOnlyList<string> UnimplementedFunctions { get; } = new[]
    {
        "SQLColumnPrivileges",
        "SQLColumns",
        "SQLForeignKeys",
        "SQLGetConnectAttr",
        "SQLGetStmtAttr",
        "SQLPrimaryKeys",
        "SQLProcedureColumns",
        "SQLProcedures",
        "SQLSetConnectAttr",
        "SQLSetStmtAttr",
        "SQLSpecialColumns",
        "SQLStatistics",
        "SQLTablePrivileges",
        "SQLTables",
    };

    public static OperationResponse Success(ulong connectionId = 0)
    {
        return new OperationResponse
        {
            Success = true,
            ConnectionId = connectionId,
            Status = OperationStatus.Success,
        };
    }

    public static OperationResponse Success(ulong connectionId, Result result, Page page)
    {
        return new OperationResponse
        {
            Success = true,
            ConnectionId = connectionId,
            Result = result,
            Page = page,
            Status = OperationStatus.Success,
        };
    }

    public static OperationResponse SuccessWithResult(ulong connectionId, Result result)
    {
        return new OperationResponse
        {
            Success = true,
            ConnectionId = connectionId,
            Result = result,
            Status = OperationStatus.Success,
        };
    }

    public static OperationResponse SuccessWithPage(ulong connectionId, Page page)
    {
        return new OperationResponse
        {
            Success = true,
            ConnectionId = connectionId,
            Page = page,
            Status = OperationStatus.Success,
        };
    }

    /// <summary>A searched DML success that reports its affected-row count.</summary>
    public static OperationResponse SuccessWithAffectedRows(ulong connectionId, ulong affectedRows)
    {
        return new OperationResponse
        {
            Success = true,
            ConnectionId = connectionId,
            Status = OperationStatus.Success,
            AffectedRows = affectedRows,
        };
    }

    /// <summary>
    /// A searched DML success whose affected-row count the backend suppressed
    /// (for example under <c>SET NOCOUNT ON</c>): the count is unavailable.
    /// </summary>
    public static OperationResponse SuccessWithUnavailableAffectedRows(ulong connectionId)
    {
        return new OperationResponse
        {
            Success = true,
            ConnectionId = connectionId,
            Status = OperationStatus.Success,
            AffectedRowsUnavailable = true,
        };
    }

    /// <summary>A searched DML that matched no rows: no diagnostic, no payload.</summary>
    public static OperationResponse NoData(ulong connectionId)
    {
        return new OperationResponse
        {
            Success = false,
            ConnectionId = connectionId,
            Status = OperationStatus.NoData,
        };
    }

    public static OperationResponse Failure(string sqlState, string message)
    {
        return new OperationResponse
        {
            Success = false,
            SqlState = sqlState,
            ErrorMessage = message,
            Status = OperationStatus.Error,
        };
    }

    /// <summary>
    /// A failure that carries one full diagnostic record, so a native error,
    /// row, and column cross the reply instead of only the legacy pair.
    /// </summary>
    public static OperationResponse FailureWithRecord(
        string sqlState,
        string message,
        int nativeError,
        long rowNumber,
        int columnNumber,
        string classOrigin)
    {
        var response = Failure(sqlState, message);
        response.Diagnostics.Add(new Diagnostic
        {
            SqlState = sqlState,
            NativeError = nativeError,
            Message = message,
            RowNumber = rowNumber,
            ColumnNumber = columnNumber,
            ClassOrigin = classOrigin,
        });
        return response;
    }

    /// <summary>
    /// The reply for an operation stopped by a statement cancel: no result, no
    /// page, and the reference's HY008 diagnostic.
    /// </summary>
    public static OperationResponse Cancelled()
    {
        return Failure("HY008", "the operation was cancelled");
    }

    public static Response Operation(ulong requestId, OperationResponse operation)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            Operation = operation,
        };
    }

    /// <summary>
    /// A refused <c>browse_connect</c> reply: the starter advertises no browse
    /// capability and declines an unexpected request.
    /// </summary>
    public static BrowseConnectResponse BrowseConnectRefusal()
    {
        return new BrowseConnectResponse
        {
            Success = false,
            SqlState = "HYC00",
            ErrorMessage = "browse_connect is not supported",
        };
    }

    public static Response BrowseConnect(ulong requestId, BrowseConnectResponse reply)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            BrowseConnect = reply,
        };
    }

    public static Response Hello(
        ulong requestId,
        string implementation,
        bool supportsStaticCursor,
        bool supportsBookmarks,
        bool supportsSetPos = true)
    {
        var hello = new HelloResponse
        {
            Version = ProtocolVersion,
            Implementation = implementation,
            // The backend observes the per-call token between rows and stops a
            // cancelled scan with HY008.
            SupportsCancel = true,
            SupportsAuthMaterial = true,
            SupportsAuthConfig = true,
            SupportsStaticCursor = supportsStaticCursor,
            SupportsBookmarks = supportsBookmarks,
            SupportsSetPos = supportsSetPos,
            // Kept advertised to mirror the Rust starter's unchanged hello; the
            // retained surface no longer returns output-parameter records.
            SupportsOutputParameters = true,
            // The backend holds and replaces one access token per connection.
            SupportsAuthRefresh = true,
            // The CSV backend acknowledges the integrated marker; it does not
            // run real SSPI (ADR 0011 decision 2).
            SupportsIntegratedAuth = true,
            // The CSV backend acknowledges the certificate marker; it loads no
            // real store, file, or TLS client certificate.
            SupportsCertificateAuth = true,
            // The CSV fixture has no databases or schemas, so this starter
            // omits the setup enumeration capability (ADR 0019 decision 1).
            SupportsEnumeration = false,
            // Decimal values travel in the 128-bit unscaled_be wire form.
            SupportsWideDecimal = true,
            // The CSV backend does not answer SQL_TXN_CAPABLE (ADR 0027 decision 1).
            SupportsTxnCapable = false,
            // The sample does not advertise SQLGetInfo capability values
            // (ADR 0028 decision 8).
            SupportsGetInfoAdvertisement = false,
        };
        hello.UnimplementedFunctions.AddRange(UnimplementedFunctions);
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            Hello = hello,
        };
    }

    /// <summary>A successful access-token replacement.</summary>
    public static RefreshAuthResponse RefreshAuthSuccess()
    {
        return new RefreshAuthResponse { Success = true };
    }

    /// <summary>
    /// A refused access-token replacement: <c>08003</c> for a connection that
    /// is not open, <c>HY000</c> for malformed material or a backend without a
    /// token.
    /// </summary>
    public static RefreshAuthResponse RefreshAuthFailure(string sqlState, string message)
    {
        return new RefreshAuthResponse
        {
            Success = false,
            SqlState = sqlState,
            ErrorMessage = message,
        };
    }

    public static Response RefreshAuth(ulong requestId, RefreshAuthResponse reply)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            RefreshAuth = reply,
        };
    }

    /// <summary>
    /// The sample's auth configuration: anonymous, Basic, integrated, and
    /// certificate.
    /// </summary>
    public static AuthConfigResponse AuthConfig()
    {
        return new AuthConfigResponse
        {
            Success = true,
            Required = AuthMethod.Unspecified,
            Methods =
            {
                AuthMethod.Anonymous,
                AuthMethod.Basic,
                AuthMethod.Integrated,
                AuthMethod.Certificate,
            },
        };
    }

    public static Response AuthConfig(ulong requestId)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            AuthConfig = AuthConfig(),
        };
    }

    public static GetInfoResponse InfoText(string text)
    {
        return new GetInfoResponse
        {
            Success = true,
            Text = text,
        };
    }

    public static GetInfoResponse InfoFailure(string sqlState, string message)
    {
        return new GetInfoResponse
        {
            Success = false,
            SqlState = sqlState,
            ErrorMessage = message,
        };
    }

    public static Response GetInfo(ulong requestId, GetInfoResponse info)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            GetInfo = info,
        };
    }

    /// <summary>
    /// A failed <c>describe_param</c> reply: no prepared statement (HY010),
    /// an out-of-range parameter (07009), or a backend that cannot describe
    /// parameters (HYC00).
    /// </summary>
    public static DescribeParamResponse DescribeParamFailure(string sqlState, string message)
    {
        return new DescribeParamResponse
        {
            Success = false,
            SqlState = sqlState,
            ErrorMessage = message,
        };
    }

    /// <summary>A successful <c>describe_param</c> reply for one marker.</summary>
    public static DescribeParamResponse DescribeParamMetadata(
        int dataType,
        ulong columnSize,
        int decimalDigits,
        int nullable)
    {
        return new DescribeParamResponse
        {
            Success = true,
            Parameter = new ParameterMetadata
            {
                DataType = dataType,
                ColumnSize = columnSize,
                DecimalDigits = decimalDigits,
                Nullable = nullable,
            },
        };
    }

    public static Response DescribeParam(ulong requestId, DescribeParamResponse parameter)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            DescribeParam = parameter,
        };
    }

    /// <summary>A successful <c>attribute</c> reply, carrying a get value.</summary>
    public static AttributeResponse AttributeSuccess(ulong? value)
    {
        var reply = new AttributeResponse
        {
            Success = true,
            Status = OperationStatus.Success,
        };
        if (value.HasValue)
        {
            reply.Integer = value.Value;
        }
        return reply;
    }

    /// <summary>A successful <c>attribute</c> reply carrying a character value.</summary>
    public static AttributeResponse AttributeTextSuccess(string text)
    {
        return new AttributeResponse
        {
            Success = true,
            Status = OperationStatus.Success,
            Text = text,
        };
    }

    /// <summary>An <c>attribute</c> reply reporting that the attribute holds no value.</summary>
    public static AttributeResponse AttributeNoData()
    {
        return new AttributeResponse
        {
            Success = false,
            Status = OperationStatus.NoData,
        };
    }

    /// <summary>A successful <c>attribute</c> reply that substituted a value (01S02).</summary>
    public static AttributeResponse AttributeWarning(ulong value)
    {
        return new AttributeResponse
        {
            Success = true,
            SqlState = "01S02",
            ErrorMessage = "Option value changed: the keyset size is substituted with 0",
            Status = OperationStatus.SuccessWithInfo,
            Integer = value,
        };
    }

    /// <summary>A failed <c>attribute</c> reply.</summary>
    public static AttributeResponse AttributeFailure(string sqlState, string message)
    {
        return new AttributeResponse
        {
            Success = false,
            SqlState = sqlState,
            ErrorMessage = message,
            Status = OperationStatus.Error,
        };
    }

    public static Response Attribute(ulong requestId, AttributeResponse attribute)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            Attribute = attribute,
        };
    }

    /// <summary>
    /// A refused <c>enumerate</c> reply: the scope is offered, so the failure
    /// is reported instead of "not supported", and no names are returned.
    /// </summary>
    public static EnumerateResponse EnumerateFailure(string sqlState, string message)
    {
        return new EnumerateResponse
        {
            Supported = true,
            Success = false,
            SqlState = sqlState,
            ErrorMessage = message,
        };
    }

    public static Response Enumerate(ulong requestId, EnumerateResponse reply)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            Enumerate = reply,
        };
    }

    /// <summary>
    /// A refusal for a <c>CancelRequest</c> that arrived despite the
    /// handshake advertising no support (no worker exists in this sample).
    /// </summary>
    public static Response CancelRefusal(ulong requestId, ulong targetRequestId)
    {
        return new Response
        {
            ProtocolVersion = ProtocolVersion,
            RequestId = requestId,
            Cancel = new CancelResponse
            {
                TargetRequestId = targetRequestId,
                Accepted = false,
                Success = false,
                SqlState = "HYC00",
                ErrorMessage = "the sidecar does not support cancellation",
            },
        };
    }
}
