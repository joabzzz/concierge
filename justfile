# Concierge - Agent Lab
# Run `just --list` to see available commands

# Default recipe
default:
    @just --list

# Build and run the server
run:
    cargo run

# Build the Rust project
build:
    cargo build --release

# Rebuild all Docker images (base and code)
docker-rebuild:
    @echo "Building concierge-base:latest..."
    cd images/base && docker build -t concierge-base:latest .
    @echo "Building concierge-code:latest..."
    cd images/code && docker build -t concierge-code:latest .
    @echo "Done! Both images rebuilt."

# Rebuild only the base image
docker-rebuild-base:
    cd images/base && docker build -t concierge-base:latest .

# Rebuild only the code image
docker-rebuild-code:
    cd images/code && docker build -t concierge-code:latest .

# Rebuild images with no cache (fresh build)
docker-rebuild-fresh:
    @echo "Building concierge-base:latest (no cache)..."
    cd images/base && docker build --no-cache -t concierge-base:latest .
    @echo "Building concierge-code:latest (no cache)..."
    cd images/code && docker build --no-cache -t concierge-code:latest .
    @echo "Done! Both images rebuilt from scratch."

# Show Docker image status
docker-status:
    @echo "Concierge Docker Images:"
    @docker images | grep concierge || echo "No concierge images found"
    @echo ""
    @echo "Running Concierge Containers:"
    @docker ps | grep concierge || echo "No running containers"

# Stop all running concierge containers
docker-stop-all:
    @echo "Stopping all concierge containers..."
    docker ps -q --filter "name=concierge-" | xargs -r docker stop
    @echo "Done."

# Clean up stopped concierge containers
docker-clean:
    @echo "Removing stopped concierge containers..."
    docker ps -aq --filter "name=concierge-" | xargs -r docker rm
    @echo "Done."

# Run database migrations
migrate:
    sqlx migrate run

# Open the web UI
open:
    open http://localhost:8080

# Run server and open UI
dev: run open

# Test container setup (verifies Goose + Beads are working)
docker-test:
    #!/usr/bin/env bash
    set -e
    echo "Testing concierge-base container..."
    docker run --rm -e ANTHROPIC_API_KEY="$ANTHROPIC_API_KEY" --entrypoint /bin/bash concierge-base:latest -c '\
        echo "=== Verification ===" && \
        echo -n "Goose: " && (command -v goose && goose --version || echo "NOT FOUND") && \
        echo -n "Beads: " && (command -v bd && bd --version || echo "NOT FOUND") && \
        echo "Config:" && cat /root/.config/goose/config.yaml && \
        echo "" && \
        echo "=== Quick Goose Test ===" && \
        goose run --no-session -t "Say: Goose is working" \
    '

# Test with a simple goal
docker-test-goal GOAL="Create a file called hello.txt with the text Hello World":
    #!/usr/bin/env bash
    set -e
    echo "Testing goal: {{GOAL}}"
    mkdir -p "$HOME/concierge/outputs/test"
    docker run --rm \
        -e ANTHROPIC_API_KEY="$ANTHROPIC_API_KEY" \
        -e GOAL="{{GOAL}}" \
        -e CONTAINER_ID="test-$RANDOM" \
        -e TASK_ID="test-task-$RANDOM" \
        -e ORCHESTRATOR_URL="http://host.docker.internal:8080" \
        -v "$HOME/concierge/outputs/test:/workspace/output" \
        concierge-base:latest
    echo "=== Output files ==="
    ls -la "$HOME/concierge/outputs/test/" 2>/dev/null || echo "No output directory"

# Run Playwright tests (requires server running on :8080)
test:
    npm test

# Run Playwright tests with UI
test-ui:
    npm run test:ui

# Run Playwright tests in headed mode (visible browser)
test-headed:
    npm run test:headed

# Run Playwright tests in debug mode
test-debug:
    npm run test:debug
