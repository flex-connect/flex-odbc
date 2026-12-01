using FlexConnect.Odbc.Proto;
using FlexOdbc.Sidecar.CSharp.Backend;

namespace FlexOdbc.Sidecar.CSharp.Controller
{
    /// <summary>Environment-level operations.</summary>
    internal static class EnvironmentHandler
    {
        public static OperationResponse AllocEnv(ISidecarBackend backend)
        {
            return backend.AllocEnv();
        }

        public static OperationResponse FreeEnv(ISidecarBackend backend)
        {
            return backend.FreeEnv();
        }

        public static OperationResponse SetEnvAttr(
            ISidecarBackend backend,
            int attribute,
            long value)
        {
            return backend.SetEnvAttr(attribute, value);
        }
    }
}
