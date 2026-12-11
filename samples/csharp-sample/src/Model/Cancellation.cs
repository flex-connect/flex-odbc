namespace FlexOdbc.Sidecar.CSharp.Model;

/// <summary>
/// A cancellation check a backend consults between scanned rows. The server
/// slot supplies one per in-flight call; a unit test can implement it with a
/// counting double.
/// </summary>
public interface ICancelToken
{
    bool IsCancelled { get; }
}

/// <summary>Never cancelled: the check for a call with no token.</summary>
public sealed class NeverCancelToken : ICancelToken
{
    public static NeverCancelToken Instance { get; } = new();

    private NeverCancelToken()
    {
    }

    public bool IsCancelled => false;
}
