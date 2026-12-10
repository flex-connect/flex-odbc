using System;
using System.Collections.Generic;
using System.Security.Cryptography;
using System.Text;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.View;

namespace FlexOdbc.Sidecar.CSharp.Backend;

/// <summary>The OAuth2 access token one open connection holds.</summary>
internal sealed class HeldToken
{
    private byte[] accessToken = Array.Empty<byte>();
    private string tokenType = string.Empty;
    private long expiresAtUnixSeconds;
    private string scope = string.Empty;
    private string issuer = string.Empty;

    /// <summary>Fires when the held access token is zeroized; test hook only.</summary>
    internal Action? ZeroizeProbe { get; set; }

    /// <summary>The decoded access token; used by tests.</summary>
    internal string AccessToken => Encoding.UTF8.GetString(accessToken);

    internal long ExpiresAtUnixSeconds => expiresAtUnixSeconds;

    internal string Scope => scope;

    internal string Issuer => issuer;

    /// <summary>Replace every held field, zeroizing the previous copy first.</summary>
    internal void Replace(OAuth2Auth auth)
    {
        Clear();
        accessToken = Encoding.UTF8.GetBytes(auth.AccessToken);
        tokenType = auth.TokenType;
        expiresAtUnixSeconds = auth.ExpiresAtUnixSeconds;
        scope = auth.Scope;
        issuer = auth.Issuer;
    }

    /// <summary>Zeroize every held field.</summary>
    internal void Clear()
    {
        if (accessToken.Length > 0)
        {
            CryptographicOperations.ZeroMemory(accessToken);
            accessToken = Array.Empty<byte>();
            ZeroizeProbe?.Invoke();
        }
        tokenType = string.Empty;
        expiresAtUnixSeconds = 0;
        scope = string.Empty;
        issuer = string.Empty;
    }
}

/// <summary>The refresh rules shared by the CSV and ODBC backends.</summary>
internal static class RefreshAuthRules
{
    /// <summary>
    /// Apply one access-token replacement. A connection that is not open is
    /// <c>08003</c> and changes nothing; malformed material is <c>HY000</c> and
    /// keeps the previous token; valid material replaces and zeroizes the
    /// previous token.
    /// </summary>
    internal static RefreshAuthResponse Apply(
        bool connected,
        ulong connectionId,
        OAuth2Auth? auth,
        Dictionary<ulong, HeldToken> tokens)
    {
        if (!connected)
        {
            return ResponseFactory.RefreshAuthFailure("08003", "connection not open");
        }
        if (auth is null)
        {
            return ResponseFactory.RefreshAuthFailure(
                "HY000",
                "refresh_auth carries no OAuth2 material");
        }
        if (auth.AccessToken.Length == 0)
        {
            return ResponseFactory.RefreshAuthFailure(
                "HY000",
                "OAuth2.access_token is empty");
        }
        if (!string.Equals(auth.TokenType, "Bearer", StringComparison.OrdinalIgnoreCase))
        {
            return ResponseFactory.RefreshAuthFailure(
                "HY000",
                "OAuth2.token_type is not Bearer");
        }
        if (!tokens.TryGetValue(connectionId, out HeldToken? token))
        {
            token = new HeldToken();
            tokens[connectionId] = token;
        }
        token.Replace(auth);
        return ResponseFactory.RefreshAuthSuccess();
    }

    /// <summary>Zeroize every held token on an environment teardown.</summary>
    internal static void ClearAll(Dictionary<ulong, HeldToken> tokens)
    {
        foreach (HeldToken token in tokens.Values)
        {
            token.Clear();
        }
        tokens.Clear();
    }
}
