using System;
using System.Collections.Concurrent;
using System.Threading;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Model;

namespace FlexOdbc.Sidecar.CSharp.Server;

/// <summary>The reply to one routed envelope. <c>Close</c> marks a free_env.</summary>
internal sealed class SessionReply
{
    public SessionReply(Response response, bool close)
    {
        Response = response;
        Close = close;
    }

    public Response Response { get; }

    public bool Close { get; }
}

/// <summary>The application's per-channel state.</summary>
internal interface ISessionHandler
{
    /// <summary>
    /// Route one envelope with its call's cancellation token. Must echo the
    /// request id.
    /// </summary>
    SessionReply Call(Request request, ICancelToken token);

    /// <summary>
    /// Connections under this session that are currently connected. The idle
    /// watcher treats a nonzero count as activity. The default reports none.
    /// </summary>
    int ConnectedCount => 0;

    /// <summary>Channel closed, idle-closed, or after a close reply.</summary>
    void Close();
}

/// <summary>
/// The cancellation token for one in-flight call, tripped by a cancel that
/// targets it. A handler checks <see cref="IsCancelled"/> between rows.
/// </summary>
internal sealed class CancelToken : ICancelToken
{
    private readonly CancellationTokenSource source = new();

    public bool IsCancelled => source.IsCancellationRequested;

    public void Cancel()
    {
        try
        {
            source.Cancel();
        }
        catch (ObjectDisposedException)
        {
            // A token whose source already went away is still cancelled.
        }
    }
}

/// <summary>One in-flight call's signal and its cancellation token.</summary>
internal sealed record InFlightCall(
    TaskCompletionSource<bool> Signal,
    CancelToken Token,
    bool Data);

/// <summary>Creates one application session per accepted channel.</summary>
internal interface ISessionFactory
{
    /// <summary>
    /// The error is logged to stderr and rejects the connection; it never
    /// reaches a client as data.
    /// </summary>
    ISessionHandler Create();
}

internal enum CallOutcomeKind
{
    Reply,
    Closed,
    Panicked,
}

internal enum BeginCallStatus
{
    Started,
    DuplicateId,
    Busy,
}

internal readonly struct BeginCallResult
{
    private BeginCallResult(BeginCallStatus status, CallRegistration? registration)
    {
        Status = status;
        Registration = registration;
    }

    public BeginCallStatus Status { get; }

    public CallRegistration? Registration { get; }

    public static BeginCallResult Started(CallRegistration registration)
    {
        return new BeginCallResult(BeginCallStatus.Started, registration);
    }

    public static BeginCallResult DuplicateId { get; } =
        new BeginCallResult(BeginCallStatus.DuplicateId, null);

    public static BeginCallResult Busy { get; } =
        new BeginCallResult(BeginCallStatus.Busy, null);
}

internal readonly struct CallOutcome
{
    private CallOutcome(CallOutcomeKind kind, SessionReply? reply)
    {
        Kind = kind;
        Reply = reply;
    }

    public CallOutcomeKind Kind { get; }

    public SessionReply? Reply { get; }

    public static CallOutcome FromReply(SessionReply reply)
    {
        return new CallOutcome(CallOutcomeKind.Reply, reply);
    }

    public static CallOutcome Closed { get; } =
        new CallOutcome(CallOutcomeKind.Closed, null);

    public static CallOutcome Panicked { get; } =
        new CallOutcome(CallOutcomeKind.Panicked, null);
}

/// <summary>
/// State shared by the service, the handler, the idle watcher, and the
/// connection cleanup. Handler calls are serialized; cancel is out of band.
/// </summary>
internal sealed class SessionSlot
{
    private readonly SemaphoreSlim handlerGate = new(1, 1);
    private readonly object stateLock = new();
    private readonly ConcurrentDictionary<ulong, InFlightCall> inFlight = new();
    private ISessionHandler? handler;
    private int closed;
    private int connected;
    private bool dataBusy;
    private long lastActivityTicks = Environment.TickCount64;

    public SessionSlot(ISessionHandler handler)
    {
        this.handler = handler;
    }

    public bool IsClosed => Volatile.Read(ref closed) != 0;

    public int InFlightCount => inFlight.Count;

    /// <summary>
    /// The handler's connected-connection count as of the last completed call.
    /// </summary>
    public int ConnectedCount => Volatile.Read(ref connected);

    public TimeSpan TimeSinceActivity =>
        TimeSpan.FromMilliseconds(Environment.TickCount64 - Interlocked.Read(ref lastActivityTicks));

    public void Touch()
    {
        Interlocked.Exchange(ref lastActivityTicks, Environment.TickCount64);
    }

    /// <summary>
    /// Register an in-flight request id with its cancellation signal and token.
    /// A duplicate in-flight id is rejected instead of overwriting, and a
    /// second data request is rejected while another data request is in flight.
    /// </summary>
    public BeginCallResult BeginCall(ulong requestId, bool data)
    {
        var signal = new TaskCompletionSource<bool>(
            TaskCreationOptions.RunContinuationsAsynchronously);
        var call = new InFlightCall(signal, new CancelToken(), data);
        lock (stateLock)
        {
            if (inFlight.ContainsKey(requestId))
            {
                return BeginCallResult.DuplicateId;
            }
            if (data && dataBusy)
            {
                return BeginCallResult.Busy;
            }
            inFlight[requestId] = call;
            if (data)
            {
                dataBusy = true;
            }
        }
        return BeginCallResult.Started(new CallRegistration(this, requestId, call));
    }

    /// <summary>
    /// Trip an in-flight target's cancellation token and signal it; true when
    /// it was still in flight. The entry stays registered until the handler
    /// really returns, so the data slot stays busy after a cancel.
    /// </summary>
    public bool Cancel(ulong targetRequestId)
    {
        InFlightCall? call;
        lock (stateLock)
        {
            if (!inFlight.TryGetValue(targetRequestId, out call))
            {
                return false;
            }
        }
        call.Token.Cancel();
        call.Signal.TrySetResult(true);
        return true;
    }

    /// <summary>
    /// Run one handler call on a worker thread. A handler exception is
    /// contained and leaves the session usable.
    /// </summary>
    public CallOutcome RunCall(Request request, CancelToken token)
    {
        if (IsClosed)
        {
            return CallOutcome.Closed;
        }
        handlerGate.Wait();
        try
        {
            if (IsClosed)
            {
                return CallOutcome.Closed;
            }
            ISessionHandler? session;
            lock (stateLock)
            {
                session = handler;
            }
            if (session is null)
            {
                return CallOutcome.Closed;
            }
            SessionReply reply;
            try
            {
                reply = session.Call(request, token);
            }
            catch (Exception)
            {
                Console.Error.WriteLine("csharp-sidecar: sidecar handler panicked");
                return CallOutcome.Panicked;
            }
            Volatile.Write(ref connected, session.ConnectedCount);
            if (reply.Close)
            {
                CloseLocked();
            }
            return CallOutcome.FromReply(reply);
        }
        finally
        {
            handlerGate.Release();
        }
    }

    /// <summary>
    /// Run the session cleanup exactly once, whichever trigger arrives
    /// first: a close reply, the channel ending, an idle close, or shutdown.
    /// </summary>
    public void CloseOnce()
    {
        if (IsClosed)
        {
            return;
        }
        handlerGate.Wait();
        try
        {
            CloseLocked();
        }
        finally
        {
            handlerGate.Release();
        }
    }

    internal void RemoveInFlight(ulong requestId)
    {
        lock (stateLock)
        {
            if (inFlight.TryRemove(requestId, out InFlightCall? call) && call.Data)
            {
                dataBusy = false;
            }
        }
    }

    private void CloseLocked()
    {
        if (Interlocked.Exchange(ref closed, 1) != 0)
        {
            return;
        }
        ISessionHandler? session;
        lock (stateLock)
        {
            session = handler;
            handler = null;
        }
        session?.Close();
    }
}

/// <summary>Removes a call's in-flight entry when released.</summary>
internal sealed class CallRegistration
{
    private readonly SessionSlot slot;
    private readonly ulong requestId;

    internal CallRegistration(SessionSlot slot, ulong requestId, InFlightCall call)
    {
        this.slot = slot;
        this.requestId = requestId;
        Cancelled = call.Signal.Task;
        Token = call.Token;
    }

    /// <summary>Completes when a cancel call targets this request id.</summary>
    public Task Cancelled { get; }

    /// <summary>The token a handler observes while this call runs.</summary>
    public CancelToken Token { get; }

    /// <summary>Removes the in-flight entry once the handler has returned.</summary>
    public void Release()
    {
        slot.RemoveInFlight(requestId);
    }
}
