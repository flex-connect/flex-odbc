package dev.flexconnect.odbc.transport;

import dev.flexconnect.odbc.proto.Response;
import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;

/** Encodes and decodes length-prefixed frames. */
public final class FrameCodec {
    /** Must match the host's frame limit. */
    private static final int MAX_FRAME_BYTES = 64 * 1024 * 1024;

    private FrameCodec() {
    }

    /** Read one frame; {@code null} means the host closed the pipe. */
    public static byte[] read(InputStream input) throws IOException {
        byte[] lengthBytes = new byte[4];
        if (!readExactly(input, lengthBytes)) {
            return null;
        }

        int length = (lengthBytes[0] & 0xFF)
            | ((lengthBytes[1] & 0xFF) << 8)
            | ((lengthBytes[2] & 0xFF) << 16)
            | ((lengthBytes[3] & 0xFF) << 24);
        if (length <= 0 || length > MAX_FRAME_BYTES) {
            System.err.println("Invalid frame length: " + length);
            return null;
        }

        byte[] payload = new byte[length];
        if (!readExactly(input, payload)) {
            return null;
        }
        return payload;
    }

    /** Write one frame. */
    public static void write(OutputStream output, Response response) throws IOException {
        write(output, response.toByteArray());
    }

    /** Write one frame from a raw payload. */
    static void write(OutputStream output, byte[] payload) throws IOException {
        int length = payload.length;
        byte[] prefix = new byte[] {
            (byte) length,
            (byte) (length >>> 8),
            (byte) (length >>> 16),
            (byte) (length >>> 24),
        };
        output.write(prefix);
        output.write(payload);
        output.flush();
    }

    private static boolean readExactly(InputStream input, byte[] buffer) throws IOException {
        int offset = 0;
        while (offset < buffer.length) {
            int read = input.read(buffer, offset, buffer.length - offset);
            if (read < 0) {
                return false;
            }
            offset += read;
        }
        return true;
    }
}
