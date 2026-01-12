# Automations

Automations are reusable agent templates. Each automation defines a system prompt and container configuration that shapes how the agent behaves.

## Default Automations

Concierge includes four default automations:

### Code Project

**ID**: `code-project`

Full software development agent for implementing projects and features.

- **Container**: `concierge-code:latest`
- **Best for**: Building applications, implementing features, complex coding tasks

### Script Writer

**ID**: `script-writer`

Specialist in writing utility scripts and automation tools.

- **Container**: `concierge-base:latest`
- **Best for**: Bash scripts, Python utilities, one-off automation

### Code Reviewer

**ID**: `code-reviewer`

Provides constructive code review feedback.

- **Container**: `concierge-base:latest`
- **Best for**: Security review, bug finding, code quality analysis
- **Required input**: Code to review

### Research Agent

**ID**: `research-agent`

Investigates topics and synthesizes findings into reports.

- **Container**: `concierge-base:latest`
- **Best for**: Comparing options, analyzing trade-offs, technical research

## Auto-Selection

When you submit a task without specifying an automation, the orchestrator analyzes your goal and selects the best match:

| Goal contains | Selected Automation |
|--------------|---------------------|
| "review" | code-reviewer |
| "script" | script-writer |
| "research", "investigate" | research-agent |
| "write code", "create", "build", "implement" | code-project |

## Using Automations

### Web UI

1. Type your goal
2. Select an automation from the dropdown (or leave as "Auto-detect")
3. Click Submit

### API

```bash
curl -X POST http://localhost:8080/api/tasks \
  -H "Content-Type: application/json" \
  -d '{
    "goal": "Review this function for security issues",
    "automation_id": "code-reviewer"
  }'
```

## Creating Custom Automations

### Web UI

1. Scroll to the **Automations** section
2. Click **+ New Automation**
3. Fill in the form:
   - **Name**: Display name (e.g., "API Tester")
   - **Description**: What this automation does
   - **Container Image**: Docker image to use
   - **System Prompt**: Instructions for the agent
4. Click **Save**

### API

```bash
curl -X POST http://localhost:8080/api/automations \
  -H "Content-Type: application/json" \
  -d '{
    "id": "api-tester",
    "name": "API Tester",
    "description": "Tests REST APIs and reports issues",
    "container_image": "concierge-base:latest",
    "system_prompt": "You are an API testing specialist..."
  }'
```

## Editing Automations

### Web UI

1. Click on any automation card
2. Modify fields in the modal
3. Click **Save**

### API

```bash
curl -X PUT http://localhost:8080/api/automations/api-tester \
  -H "Content-Type: application/json" \
  -d '{
    "name": "API Tester v2",
    "system_prompt": "Updated instructions..."
  }'
```

## Deleting Automations

### Web UI

1. Click on the automation card
2. Click **Delete** button
3. Confirm deletion

### API

```bash
curl -X DELETE http://localhost:8080/api/automations/api-tester
```

## Writing Good System Prompts

A good system prompt should include:

### 1. Role Definition

```markdown
You are an expert Python developer specializing in data processing.
```

### 2. Capabilities

```markdown
## Capabilities
- Full access to a Linux environment
- Python 3, pip, common data science libraries
- Can create files and run commands
```

### 3. Process

```markdown
## Process
1. Understand the requirements
2. Plan the implementation
3. Write clean, documented code
4. Test the solution
5. Report results
```

### 4. Guidelines

```markdown
## Guidelines
- Write production-quality code
- Include error handling
- Add comments for complex logic
- Report progress at each step
```

### 5. Output Format

```markdown
## Output Format
Report your work using:
- What you accomplished
- Files created/modified
- How to run/use the result
```

## Example: Custom Automation

Here's a complete example for a documentation writer:

```json
{
  "id": "doc-writer",
  "name": "Documentation Writer",
  "description": "Writes clear technical documentation",
  "container_image": "concierge-base:latest",
  "system_prompt": "# Documentation Writer\n\nYou are a technical writer who creates clear, concise documentation.\n\n## Process\n1. Understand what needs documenting\n2. Identify the target audience\n3. Structure the content logically\n4. Write clear explanations with examples\n5. Review for clarity and completeness\n\n## Guidelines\n- Use simple language\n- Include code examples where relevant\n- Add section headers for navigation\n- Define technical terms\n\n## Output\nProvide well-structured Markdown documentation."
}
```

## Container Images

Each automation specifies a container image:

- **concierge-base:latest**: Ubuntu with curl, wget, git, jq, Python 3
- **concierge-code:latest**: Base + Node.js, Rust, Go, build tools

You can create custom images for specialized needs:

```dockerfile
FROM concierge-base:latest

# Add your tools
RUN apt-get update && apt-get install -y \
    your-custom-tools

# Or install Python packages
RUN pip3 install your-packages
```

Build and use:
```bash
docker build -t my-custom-image:latest .
```

Then reference `my-custom-image:latest` in your automation.
