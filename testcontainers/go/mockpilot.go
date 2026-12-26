// Package mockpilot provides a Testcontainers module for running MockPilot
// API mock server in integration tests.
//
// Example usage:
//
//	ctx := context.Background()
//	container, err := mockpilot.Start(ctx)
//	if err != nil {
//	    log.Fatal(err)
//	}
//	defer container.Terminate(ctx)
//
//	client := container.Client()
//	err = client.StubFor(ctx, mockpilot.StubMapping{
//	    Request:  mockpilot.RequestPattern{Method: "GET", URLPath: "/api/hello"},
//	    Response: mockpilot.ResponseDefinition{Status: 200, Body: `{"message": "hello"}`},
//	})
package mockpilot

import (
	"context"
	"fmt"
	"time"

	"github.com/docker/go-connections/nat"
	"github.com/testcontainers/testcontainers-go"
	"github.com/testcontainers/testcontainers-go/wait"
)

const (
	// DefaultImage is the default Docker image for MockPilot.
	DefaultImage = "mockpilot/mockpilot"
	// DefaultTag is the default Docker image tag.
	DefaultTag = "latest"
	// MockPort is the default port for mock traffic.
	MockPort = 8080
	// AdminPort is the default port for the admin API.
	AdminPort = 8081
)

// ContainerOption configures a MockPilotContainer before starting.
type ContainerOption func(*containerConfig)

type containerConfig struct {
	image          string
	tag            string
	startupTimeout time.Duration
}

// WithImage sets a custom Docker image name.
func WithImage(image string) ContainerOption {
	return func(c *containerConfig) {
		c.image = image
	}
}

// WithTag sets the Docker image tag.
func WithTag(tag string) ContainerOption {
	return func(c *containerConfig) {
		c.tag = tag
	}
}

// WithStartupTimeout sets the maximum time to wait for the container to start.
func WithStartupTimeout(d time.Duration) ContainerOption {
	return func(c *containerConfig) {
		c.startupTimeout = d
	}
}

// MockPilotContainer wraps a started Testcontainers container running MockPilot.
type MockPilotContainer struct {
	testcontainers.Container
	mockPort  int
	adminPort int
	host      string
	client    *Client
}

// Start creates and starts a new MockPilot container.
func Start(ctx context.Context, opts ...ContainerOption) (*MockPilotContainer, error) {
	cfg := &containerConfig{
		image:          DefaultImage,
		tag:            DefaultTag,
		startupTimeout: 30 * time.Second,
	}
	for _, opt := range opts {
		opt(cfg)
	}

	imageName := fmt.Sprintf("%s:%s", cfg.image, cfg.tag)

	req := testcontainers.ContainerRequest{
		Image:        imageName,
		Env:          map[string]string{"MOCKPILOT_ADMIN_BIND": "0.0.0.0"},
		ExposedPorts: []string{fmt.Sprintf("%d/tcp", MockPort), fmt.Sprintf("%d/tcp", AdminPort)},
		WaitingFor: wait.ForHTTP("/health").
			WithPort(nat.Port(fmt.Sprintf("%d/tcp", AdminPort))).
			WithStatusCodeMatcher(func(status int) bool { return status == 200 }).
			WithStartupTimeout(cfg.startupTimeout),
	}

	container, err := testcontainers.GenericContainer(ctx, testcontainers.GenericContainerRequest{
		ContainerRequest: req,
		Started:          true,
	})
	if err != nil {
		return nil, fmt.Errorf("failed to start MockPilot container: %w", err)
	}

	host, err := container.Host(ctx)
	if err != nil {
		return nil, fmt.Errorf("failed to get container host: %w", err)
	}

	mockMapped, err := container.MappedPort(ctx, nat.Port(fmt.Sprintf("%d/tcp", MockPort)))
	if err != nil {
		return nil, fmt.Errorf("failed to get mock port mapping: %w", err)
	}

	adminMapped, err := container.MappedPort(ctx, nat.Port(fmt.Sprintf("%d/tcp", AdminPort)))
	if err != nil {
		return nil, fmt.Errorf("failed to get admin port mapping: %w", err)
	}

	return &MockPilotContainer{
		Container: container,
		mockPort:  mockMapped.Int(),
		adminPort: adminMapped.Int(),
		host:      host,
	}, nil
}

// GetMockURL returns the base URL for mock traffic.
func (c *MockPilotContainer) GetMockURL() string {
	return fmt.Sprintf("http://%s:%d", c.host, c.mockPort)
}

// GetAdminURL returns the base URL for the admin API.
func (c *MockPilotContainer) GetAdminURL() string {
	return fmt.Sprintf("http://%s:%d", c.host, c.adminPort)
}

// Client returns a lazily-created admin API client.
func (c *MockPilotContainer) Client() *Client {
	if c.client == nil {
		c.client = NewClient(c.GetAdminURL())
	}
	return c.client
}

// StubFor is a shorthand for Client().StubFor(ctx, stub).
func (c *MockPilotContainer) StubFor(ctx context.Context, stub StubMapping) (string, error) {
	return c.Client().StubFor(ctx, stub)
}

// ImportOpenAPI is a shorthand for Client().ImportOpenAPI(ctx, spec).
func (c *MockPilotContainer) ImportOpenAPI(ctx context.Context, spec string) error {
	return c.Client().ImportOpenAPI(ctx, spec)
}

// Reset is a shorthand for Client().Reset(ctx).
func (c *MockPilotContainer) Reset(ctx context.Context) error {
	return c.Client().Reset(ctx)
}
