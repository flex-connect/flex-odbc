package dev.flexconnect.odbc;

import dev.flexconnect.odbc.backend.CsvBackend;
import dev.flexconnect.odbc.backend.SidecarBackend;
import dev.flexconnect.odbc.server.GrpcOptions;
import dev.flexconnect.odbc.server.SidecarServer;
import java.io.BufferedInputStream;
import java.io.BufferedOutputStream;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Composition root: select the CSV backend and serve frames. */
public final class Main {
    private Main() {
    }

    public static void main(String[] args) throws IOException {
        if (GrpcOptions.isGrpcRequested(args)) {
            System.exit(GrpcOptions.run(args));
            return;
        }

        SidecarBackend backend;
        try {
            backend = CsvBackend.loadFromEnvironment();
        } catch (RuntimeException ex) {
            System.err.println("Java sidecar: " + ex.getMessage());
            System.exit(1);
            return;
        }

        InputStream input = new BufferedInputStream(System.in);
        OutputStream output = new BufferedOutputStream(System.out);
        SidecarServer.serve(input, output, backend);
    }
}
