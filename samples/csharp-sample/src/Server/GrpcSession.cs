using System;
using System.Collections.Concurrent;
using System.Threading;
using System.Threading.Tasks;
using FlexConnect.Odbc.Proto;

namespace FlexOdbc.Sidecar.CSharp.Server
{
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
        /// <summary>Route one envelope. Must echo the request id.</summary>
        SessionReply Call(Request request);

        /// <summary>Channel closed, idle-closed, or after a close reply.</summary>
        void Close();
    }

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
        private readonly ConcurrentDictionary<ulong, TaskCompletionSource<bool>> inFlight = new();
        private ISessionHandler? handler;
        private int closed;
        private long lastActivityTicks = Environment.TickCount64;

        public SessionSlot(ISessionHandler handler)
        {
            this.handler = handler;
        }

        public bool IsClosed => Volatile.Read(ref closed) != 0;

        public int InFlightCount => inFlight.Count;

        public TimeSpan TimeSinceActivity =>
            TimeSpan.FromMilliseconds(Environment.TickCount64 - Interlocked.Read(ref lastActivityTicks));

        public void Touch()
        {
            Interlocked.Exchange(ref lastActivityTicks, Environment.TickCount64);
        }

        /// <summary>
        /// Register an in-flight request id and its cancellation signal. A
        /// duplicate in-flight id is rejected instead of overwriting.
        /// </summary>
        public CallRegistration? BeginCall(ulong requestId)
        {
            var signal = new TaskCompletionSource<bool>(
                TaskCreationOptions.RunContinuationsAsynchronously);
            if (!inFlight.TryAdd(requestId, signal))
            {
                return null;
            }
            return new CallRegistration(this, requestId, signal);
        }

        /// <summary>Signal an in-flight target; true when it was still in flight.</summary>
        public bool Cancel(ulong targetRequestId)
        {
            if (inFlight.TryRemove(targetRequestId, out TaskCompletionSource<bool>? signal))
            {
                signal.TrySetResult(true);
                return true;
            }
            return false;
        }

        /// <summary>
        /// Run one handler call on a worker thread. A handler exception is
        /// contained and leaves the session usable.
        /// </summary>
        public CallOutcome RunCall(Request request)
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
                    reply = session.Call(request);
                }
                catch (Exception)
                {
                    Console.Error.WriteLine("csharp-sidecar: sidecar handler panicked");
                    return CallOutcome.Panicked;
                }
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
            inFlight.TryRemove(requestId, out _);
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

    /// <summary>Removes a call's in-flight entry when disposed.</summary>
    internal sealed class CallRegistration : IDisposable
    {
        private readonly SessionSlot slot;
        private readonly ulong requestId;

        internal CallRegistration(SessionSlot slot, ulong requestId, TaskCompletionSource<bool> signal)
        {
            this.slot = slot;
            this.requestId = requestId;
            Cancelled = signal.Task;
        }

        /// <summary>Completes when a cancel call targets this request id.</summary>
        public Task Cancelled { get; }

        public void Dispose()
        {
            slot.RemoveInFlight(requestId);
        }
    }
}
