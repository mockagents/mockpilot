package org.mockpilot.testcontainers;

/**
 * Exception thrown when communication with the MockPilot admin API fails.
 */
public class MockPilotClientException extends RuntimeException {

    public MockPilotClientException(String message) {
        super(message);
    }

    public MockPilotClientException(String message, Throwable cause) {
        super(message, cause);
    }
}
