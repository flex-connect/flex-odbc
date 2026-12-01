package dev.flexconnect.odbc.server;

import com.google.protobuf.InvalidProtocolBufferException;
import dev.flexconnect.odbc.backend.SidecarBackend;
import dev.flexconnect.odbc.controller.RequestRouter;
import dev.flexconnect.odbc.controller.RoutingResult;
import dev.flexconnect.odbc.proto.Request;
import dev.flexconnect.odbc.transport.FrameCodec;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Reads frames, routes requests, and writes responses until close or EOF. */
public final class SidecarServer {
    private SidecarServer() {
    }

    public static void serve(InputStream input, OutputStream output, SidecarBackend backend)
            throws IOException {
        while (true) {
            byte[] frame = FrameCodec.read(input);
            if (frame == null) {
                break;
            }

            Request request;
            try {
                request = Request.parseFrom(frame);
            } catch (InvalidProtocolBufferException ex) {
                System.err.println("Could not decode the request: " + ex.getMessage());
                break;
            }

            RoutingResult result = RequestRouter.route(request, backend);
            FrameCodec.write(output, result.response());
            if (result.close()) {
                break;
            }
        }
    }
}
