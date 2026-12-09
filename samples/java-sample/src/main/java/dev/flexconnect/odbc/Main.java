package dev.flexconnect.odbc;

import dev.flexconnect.odbc.server.GrpcOptions;

/** Composition root: run the gRPC server. */
public final class Main {
    private Main() {
    }

    public static void main(String[] args) {
        System.exit(GrpcOptions.run(args));
    }
}
