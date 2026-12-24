using System;
using System.Globalization;
using System.Text;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>How the listener authenticated the channel.</summary>
internal enum AuthMethod
{
    BearerToken,
    MutualTls,
    BearerTokenAndMutualTls,
}

internal static class AuthMethodNames
{
    /// <summary>The frozen audit-line spelling.</summary>
    public static string WireName(this AuthMethod method)
    {
        return method switch
        {
            AuthMethod.BearerToken => "bearer_token",
            AuthMethod.MutualTls => "mutual_tls",
            AuthMethod.BearerTokenAndMutualTls => "bearer_token+mutual_tls",
            _ => throw new ArgumentOutOfRangeException(nameof(method)),
        };
    }
}

/// <summary>
/// The authenticated identity and the governed request a policy decides.
/// <see cref="ConnectionString"/> is the raw connection string, present for
/// <c>connect</c> and <c>browse_connect</c>; it may contain credentials and
/// is never logged.
/// </summary>
internal sealed record RequestContext(
    AuthMethod Method,
    string Principal,
    string Operation,
    ulong? ConnectionId,
    ulong? StatementId,
    string? ConnectionString);

/// <summary>A policy's verdict. The reason is audit-only.</summary>
internal sealed record Decision(bool Allowed, string? Reason)
{
    /// <summary>Allow the request and dispatch it normally.</summary>
    public static Decision Allow() => new(true, null);

    /// <summary>Deny the request with an audit-only reason.</summary>
    public static Decision Deny(string reason) => new(false, reason);
}

/// <summary>One listener's authorization policy; cheap and non-blocking.</summary>
internal interface IAuthorizationPolicy
{
    Decision Decide(RequestContext context);
}

/// <summary>The pure audit-line formatter the dispatch path renders.</summary>
internal static class AuditFormatter
{
    private const string Prefix = "csharp-sidecar";
    private const int ValueLimit = 128;

    /// <summary>
    /// Render one decision's audit line. The dispatch path writes this exact
    /// string to stderr; it never contains a credential or the connection
    /// string.
    /// </summary>
    public static string FormatAuditLine(Decision decision, RequestContext context)
    {
        string verdict = decision.Allowed ? "allow" : "deny";
        string principal = Sanitize(context.Principal, replaceSpace: true);
        string reason = decision.Reason is null
            ? "-"
            : Sanitize(decision.Reason, replaceSpace: false);
        return Prefix
            + " authorization decision=" + verdict
            + " principal=" + principal
            + " method=" + context.Method.WireName()
            + " operation=" + context.Operation
            + " connection_id=" + FormatId(context.ConnectionId)
            + " statement_id=" + FormatId(context.StatementId)
            + " reason=" + reason;
    }

    private static string FormatId(ulong? id)
    {
        return id.HasValue
            ? id.Value.ToString(CultureInfo.InvariantCulture)
            : "-";
    }

    /// <summary>
    /// Replace control characters (and, for a principal, ASCII spaces) with
    /// <c>?</c>, truncate to 128 characters, and render an empty value as
    /// <c>-</c>.
    /// </summary>
    private static string Sanitize(string? value, bool replaceSpace)
    {
        if (string.IsNullOrEmpty(value))
        {
            return "-";
        }
        var rendered = new StringBuilder(Math.Min(value.Length, ValueLimit));
        int count = 0;
        foreach (Rune rune in value.EnumerateRunes())
        {
            if (count >= ValueLimit)
            {
                break;
            }
            count++;
            if (rune.Value <= 0x1f || rune.Value == 0x7f)
            {
                rendered.Append('?');
            }
            else if (replaceSpace && rune.Value == ' ')
            {
                rendered.Append('?');
            }
            else
            {
                rendered.Append(rune.ToString());
            }
        }
        return rendered.Length == 0 ? "-" : rendered.ToString();
    }
}
