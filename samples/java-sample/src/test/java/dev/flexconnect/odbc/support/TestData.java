package dev.flexconnect.odbc.support;

import dev.flexconnect.odbc.backend.H2Backend;
import java.nio.file.Files;
import java.nio.file.Path;

/** Shared fixture-directory and backend helpers for the Java sample tests. */
public final class TestData {
    private TestData() {
    }

    public static Path dataDir() {
        Path directory = Path.of(System.getProperty("user.dir")).toAbsolutePath();
        while (directory != null) {
            Path candidate = directory.resolve("test-data/customers.csv");
            if (Files.exists(candidate)) {
                return candidate.getParent();
            }
            directory = directory.getParent();
        }
        throw new IllegalStateException(
            "test-data not found above " + System.getProperty("user.dir"));
    }

    /** A fresh H2 backend seeded from {@link #dataDir()}, one per call. */
    public static H2Backend backend() {
        return H2Backend.load(dataDir());
    }
}
