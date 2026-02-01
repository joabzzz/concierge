const API = "/api";

let currentStatusFilter = "";
let selectedTaskId = null;
let selectedContainerId = null;
let dockerAvailable = false;
let automations = [];
let chainEventSource = null;
let chainEntries = [];

// Theme management
function toggleTheme() {
  const html = document.documentElement;
  const current = html.getAttribute("data-theme");
  const next = current === "light" ? "dark" : "light";
  html.setAttribute("data-theme", next);
  localStorage.setItem("theme", next);
  updateThemeButton(next);
}

function updateThemeButton(theme) {
  const btn = document.querySelector(".theme-toggle");
  if (btn) {
    btn.textContent = theme === "light" ? "Dark" : "Light";
  }
}

function initTheme() {
  const saved = localStorage.getItem("theme") || "dark";
  document.documentElement.setAttribute("data-theme", saved);
  updateThemeButton(saved);
}

initTheme();

async function fetchStatus() {
  try {
    const res = await fetch(`${API}/status`);
    const data = await res.json();
    const el = document.getElementById("status");
    dockerAvailable = data.docker;
    el.textContent = `v${data.version}${data.docker ? " + Docker" : ""}`;
    el.className = "status ok";
  } catch (e) {
    const el = document.getElementById("status");
    el.textContent = "Disconnected";
    el.className = "status error";
  }
}

async function fetchTasks() {
  const url = currentStatusFilter
    ? `${API}/tasks?status=${currentStatusFilter}`
    : `${API}/tasks`;

  try {
    const res = await fetch(url);
    const tasks = await res.json();
    renderTasks(tasks);
  } catch (e) {
    console.error("Failed to fetch tasks:", e);
  }
}

async function fetchContainers() {
  if (!dockerAvailable) {
    document.getElementById("containers-list").innerHTML =
      '<div class="empty-state">Docker not available</div>';
    return;
  }

  try {
    const res = await fetch(`${API}/containers`);
    if (!res.ok) {
      throw new Error("Failed to fetch containers");
    }
    const containers = await res.json();
    renderContainers(containers);
  } catch (e) {
    console.error("Failed to fetch containers:", e);
    document.getElementById("containers-list").innerHTML =
      '<div class="empty-state">Failed to load containers</div>';
  }
}

async function fetchAutomations() {
  try {
    const res = await fetch(`${API}/automations`);
    automations = await res.json();
    renderAutomations(automations);
    populateAutomationSelect(automations);
  } catch (e) {
    console.error("Failed to fetch automations:", e);
  }
}

function renderAutomations(automations) {
  const container = document.getElementById("automations-list");

  if (automations.length === 0) {
    container.innerHTML =
      '<div class="empty-state">No automations defined</div>';
    return;
  }

  container.innerHTML = automations
    .map(
      (a) => `
        <div class="automation-card" data-id="${a.id}" onclick="editAutomation('${a.id}')">
            <div class="automation-name">${escapeHtml(a.name)}</div>
            <div class="automation-desc">${escapeHtml(a.description || "")}</div>
            <div class="automation-image">${escapeHtml(a.container_image)}</div>
        </div>
    `,
    )
    .join("");
}

function openAutomationModal(automation = null) {
  const modal = document.getElementById("automation-modal");
  const title = document.getElementById("modal-title");
  const deleteBtn = document.getElementById("delete-automation");

  if (automation) {
    title.textContent = "Edit Automation";
    document.getElementById("automation-id").value = automation.id;
    document.getElementById("automation-name").value = automation.name;
    document.getElementById("automation-description").value =
      automation.description || "";
    document.getElementById("automation-image").value =
      automation.container_image;
    document.getElementById("automation-prompt").value =
      automation.system_prompt;
    deleteBtn.style.display = "block";
  } else {
    title.textContent = "New Automation";
    document.getElementById("automation-id").value = "";
    document.getElementById("automation-name").value = "";
    document.getElementById("automation-description").value = "";
    document.getElementById("automation-image").value = "concierge-base:latest";
    document.getElementById("automation-prompt").value = "";
    deleteBtn.style.display = "none";
  }

  modal.style.display = "flex";
}

function closeAutomationModal() {
  document.getElementById("automation-modal").style.display = "none";
}

async function editAutomation(id) {
  const automation = automations.find((a) => a.id === id);
  if (automation) {
    openAutomationModal(automation);
  }
}

async function saveAutomation(e) {
  e.preventDefault();

  const id = document.getElementById("automation-id").value;
  const data = {
    name: document.getElementById("automation-name").value,
    description:
      document.getElementById("automation-description").value || null,
    container_image: document.getElementById("automation-image").value,
    system_prompt: document.getElementById("automation-prompt").value,
  };

  try {
    if (id) {
      // Update existing
      await fetch(`${API}/automations/${id}`, {
        method: "PUT",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(data),
      });
    } else {
      // Create new
      const newId = data.name
        .toLowerCase()
        .replace(/\s+/g, "-")
        .replace(/[^a-z0-9-]/g, "");
      await fetch(`${API}/automations`, {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ id: newId, ...data }),
      });
    }

    closeAutomationModal();
    fetchAutomations();
  } catch (e) {
    console.error("Failed to save automation:", e);
    alert("Failed to save automation");
  }
}

async function deleteAutomation() {
  const id = document.getElementById("automation-id").value;
  if (!id || !confirm("Delete this automation?")) return;

  try {
    await fetch(`${API}/automations/${id}`, { method: "DELETE" });
    closeAutomationModal();
    fetchAutomations();
  } catch (e) {
    console.error("Failed to delete automation:", e);
    alert("Failed to delete automation");
  }
}

function populateAutomationSelect(automations) {
  const select = document.getElementById("automation-select");
  // Keep first option (auto-detect)
  select.innerHTML = '<option value="">Auto-detect agent</option>';

  automations.forEach((a) => {
    const option = document.createElement("option");
    option.value = a.id;
    option.textContent = a.name;
    select.appendChild(option);
  });
}

function renderTasks(tasks) {
  const container = document.getElementById("tasks-list");

  if (tasks.length === 0) {
    container.innerHTML = '<div class="empty-state">No tasks yet</div>';
    return;
  }

  container.innerHTML = tasks
    .map((task) => {
      const title = generateShortTitle(task.goal);
      const subtitle =
        task.goal.length > 80 ? task.goal.substring(0, 77) + "..." : task.goal;
      return `
        <div class="task-item" data-id="${task.id}" onclick="selectTask('${task.id}')">
            <div class="task-status ${task.status}"></div>
            <div class="task-content">
                <div class="task-title">${escapeHtml(title)}</div>
                <div class="task-subtitle">${escapeHtml(subtitle)}</div>
            </div>
        </div>
    `;
    })
    .join("");
}

async function renderContainers(containers) {
  const el = document.getElementById("containers-list");

  if (containers.length === 0) {
    el.innerHTML = '<div class="empty-state">No active containers</div>';
    return;
  }

  // Fetch task details for each container to get the goal
  const containerHtmlPromises = containers.map(async (c) => {
    // Try to get task info from DB container record
    let fileCount = 0;
    try {
      const res = await fetch(`${API}/outputs/${c.id}`);
      if (res.ok) {
        const data = await res.json();
        if (data.files && data.files.length > 0) {
          fileCount = data.files.length;
        }
      }
    } catch (e) {}

    const title = c.title || "Project";
    const subtitle = c.goal
      ? c.goal.length > 80
        ? c.goal.substring(0, 77) + "..."
        : c.goal
      : "";
    const containerUp = c.status.toLowerCase().includes("up");
    const taskComplete = c.task_status === "completed";
    const taskFailed = c.task_status === "failed";
    const agentWorking = containerUp && !taskComplete && !taskFailed;
    const model = c.model || "Agent";

    // Calculate elapsed time from container created timestamp
    let elapsedStr = "";
    if (agentWorking && c.created) {
      const createdMs = c.created * 1000; // Unix timestamp in seconds
      const elapsed = Date.now() - createdMs;
      elapsedStr = formatDuration(elapsed);
    }

    // Build status badge based on state:
    // - Agent working: spinner + "Working" + elapsed time
    // - Task complete + container up: checkmark + "Serving"
    // - Task failed: red "Failed"
    // - Container stopped: gray "Stopped"
    let statusClass, statusContent;
    if (agentWorking) {
      statusClass = "working";
      statusContent = `<span class="status-spinner"></span>Working${elapsedStr ? ` <span class="elapsed-time">${elapsedStr}</span>` : ""}`;
    } else if (taskFailed) {
      statusClass = "failed";
      statusContent = "Failed";
    } else if (taskComplete && containerUp) {
      statusClass = "serving";
      statusContent = `<span class="status-check">✓</span>Serving`;
    } else if (taskComplete) {
      statusClass = "completed";
      statusContent = `<span class="status-check">✓</span>Done`;
    } else if (!containerUp) {
      statusClass = "stopped";
      statusContent = "Stopped";
    } else {
      statusClass = "running";
      statusContent = "Running";
    }

    // Check if container has a mapped port for HTTP server
    const hasPort = c.port && c.port > 0;
    const portInfo = hasPort ? `<span class="port-info">:${c.port}</span>` : "";

    return `
        <div class="container-item" data-id="${c.id}" data-task-id="${c.task_id || ""}" data-created="${c.created || 0}">
            <div class="container-header">
                <div class="container-title">${escapeHtml(title)}${portInfo}</div>
                <span class="status-badge ${statusClass}">${statusContent}</span>
            </div>
            ${subtitle ? `<div class="container-subtitle">${escapeHtml(subtitle)}</div>` : ""}
            <div class="container-meta">
                <span class="model-info">${model}</span>
                ${fileCount > 0 ? `<span class="file-count">${fileCount} file${fileCount > 1 ? "s" : ""}</span>` : ""}
            </div>
            <div class="container-actions">
                ${hasPort ? `<button class="view-app-btn" onclick="viewApp(${c.port})">View App</button>` : ""}
                <button onclick="viewContainerOutputs('${c.id}')">Open</button>
                <button class="edit-btn" onclick="openEditModal('${c.id}', '${c.task_id || ""}', '${escapeHtml(title).replace(/'/g, "\\'")}')">Edit</button>
                ${containerUp ? `<button class="shell-btn" onclick="openShell('${c.id}')">Shell</button>` : ""}
                ${containerUp ? `<button class="stop" onclick="stopContainer('${c.id}')">Stop</button>` : ""}
            </div>
        </div>
    `;
  });

  const containerHtml = await Promise.all(containerHtmlPromises);
  el.innerHTML = containerHtml.join("");
}

async function selectTask(taskId) {
  // Close previous SSE connection if switching tasks
  if (chainEventSource) {
    chainEventSource.close();
    chainEventSource = null;
  }

  selectedTaskId = taskId;
  chainEntries = [];

  // Update UI selection
  document.querySelectorAll(".task-item").forEach((el) => {
    el.style.background = el.dataset.id === taskId ? "#1f1f1f" : "";
  });

  // Show and populate chain panel
  const chainPanel = document.getElementById("chain-panel");
  chainPanel.style.display = "block";

  // Hide logs panel
  document.getElementById("logs-panel").style.display = "none";

  // First, fetch existing chain entries
  try {
    const res = await fetch(`${API}/tasks/${taskId}/chain`);
    chainEntries = await res.json();
    renderChain(chainEntries);
  } catch (e) {
    console.error("Failed to fetch chain:", e);
  }

  // Open SSE stream for live updates
  chainEventSource = new EventSource(`${API}/tasks/${taskId}/chain/stream`);
  chainEventSource.onmessage = (event) => {
    try {
      const data = JSON.parse(event.data);
      if (data.done) {
        chainEventSource.close();
        chainEventSource = null;
        // Final refresh to get terminal state
        fetchTasks();
        fetchContainers();
        return;
      }
      // Check if this entry is already in our list (by id)
      if (!chainEntries.find((e) => e.id === data.id)) {
        chainEntries.push(data);
        renderChain(chainEntries);
      }
    } catch (e) {
      // Ignore keepalive comments and parse errors
    }
  };
  chainEventSource.onerror = () => {
    // SSE connection lost - fall back to polling on next interval
    if (chainEventSource) {
      chainEventSource.close();
      chainEventSource = null;
    }
  };
}

function renderChain(chain) {
  const container = document.getElementById("chain-log");

  if (chain.length === 0) {
    container.innerHTML = '<div class="empty-state">No chain entries yet</div>';
    return;
  }

  // Find container ID from spawn entry
  let taskContainerId = null;
  for (const entry of chain) {
    try {
      const parsed =
        typeof entry.content === "string"
          ? JSON.parse(entry.content)
          : entry.content;
      if (entry.entry_type === "spawn" && parsed.container_id) {
        taskContainerId = parsed.container_id;
        break;
      }
    } catch (e) {}
  }

  // Add outputs button and feedback form at top if we have a container
  let headerHtml = "";
  if (taskContainerId) {
    headerHtml = `<div class="chain-actions">
      <button class="outputs-btn" onclick="viewContainerOutputs('${taskContainerId}')">View Outputs</button>
    </div>
    <div class="feedback-form">
      <input type="text" id="feedback-input" placeholder="Request changes (e.g., 'make it dark mode')..." />
      <button onclick="sendFeedback()">Send Feedback</button>
    </div>`;
  }

  // Check if task is still running (last entry is not complete/error)
  const lastEntry = chain[chain.length - 1];
  const isRunning =
    lastEntry && !["complete", "error"].includes(lastEntry.entry_type);

  // Build timeline HTML with durations
  const timelineHtml = chain
    .map((entry, index) => {
      let content;
      let summary;
      try {
        const parsed =
          typeof entry.content === "string"
            ? JSON.parse(entry.content)
            : entry.content;
        content = JSON.stringify(parsed, null, 2);
        // Extract a summary from the content
        summary = extractSummary(parsed, entry.entry_type);
      } catch {
        content = entry.content;
        summary = String(entry.content).substring(0, 60);
      }

      // Calculate duration to next entry (or to now if last/running)
      const entryTime = new Date(entry.timestamp);
      let duration = "";
      if (index < chain.length - 1) {
        const nextTime = new Date(chain[index + 1].timestamp);
        duration = formatDuration(nextTime - entryTime);
      } else if (isRunning) {
        duration = formatDuration(Date.now() - entryTime);
      }

      // Add running class to the last bead if task is running
      const isLastAndRunning = isRunning && index === chain.length - 1;
      const beadClass = `timeline-bead ${entry.entry_type}${isLastAndRunning ? " running" : ""}`;

      // Format timestamp as simple time
      const timeStr = formatSimpleTime(entry.timestamp);

      return `
        <div class="timeline-item" data-index="${index}">
          <div class="${beadClass}"></div>
          <div class="timeline-content" onclick="toggleTimelineItem(${index})">
            <div class="timeline-header">
              <span class="timeline-type">${formatEntryType(entry.entry_type)}</span>
              <span class="timeline-meta">
                <span class="timeline-time">${timeStr}</span>
                ${duration ? `<span class="timeline-duration">${duration}</span>` : ""}
              </span>
            </div>
            <div class="timeline-summary">${escapeHtml(summary)}</div>
            <div class="timeline-details">
              <div class="timeline-details-content">${escapeHtml(content)}</div>
            </div>
          </div>
        </div>
      `;
    })
    .join("");

  container.innerHTML =
    headerHtml + `<div class="chain-timeline">${timelineHtml}</div>`;
}

// Extract a meaningful summary from chain entry content
function extractSummary(content, entryType) {
  if (!content) return "";

  // Handle different entry types
  switch (entryType) {
    case "spawn":
      if (content.goose_version) {
        const beads = content.beads_available ? " + Beads" : "";
        return `Goose ${content.goose_version}${beads} | ${content.model || "unknown"}`;
      }
      if (content.automation) return `Starting ${content.automation} agent`;
      if (content.container_id) return `Container ${content.container_id}`;
      break;
    case "think":
      if (content.message) return content.message;
      if (content.response) return String(content.response).substring(0, 60);
      break;
    case "execute":
      if (content.action) return content.action;
      if (content.command) return `$ ${content.command}`;
      if (content.file) return `Writing ${content.file}`;
      break;
    case "plan":
      if (content.tasks) return `${content.tasks.length} tasks planned`;
      if (content.message) return content.message;
      break;
    case "checkpoint":
      if (content.beads_summary) {
        const b = content.beads_summary;
        return `${b.completed}/${b.total_tasks} tasks complete`;
      }
      if (content.message) return content.message;
      break;
    case "subtask_complete":
      if (content.task) return `Completed: ${content.task}`;
      break;
    case "complete":
      if (content.summary) return content.summary;
      if (content.message) return content.message;
      return "Task completed successfully";
    case "error":
      if (content.error) return content.error;
      if (content.message) return content.message;
      return "Task failed";
  }

  // Fallback: try common fields
  if (content.message) return String(content.message).substring(0, 60);
  if (content.summary) return String(content.summary).substring(0, 60);

  // Last resort: stringify and truncate
  const str = JSON.stringify(content);
  return str.length > 60 ? str.substring(0, 57) + "..." : str;
}

// Format entry type for display
function formatEntryType(type) {
  const labels = {
    spawn: "Spawn",
    think: "Thinking",
    execute: "Execute",
    plan: "Planning",
    checkpoint: "Checkpoint",
    subtask_complete: "Subtask Done",
    complete: "Complete",
    error: "Error",
  };
  return labels[type] || type.charAt(0).toUpperCase() + type.slice(1);
}

// Format timestamp as relative time
function formatRelativeTime(dateStr) {
  const date = new Date(dateStr);
  const now = new Date();
  const diffMs = now - date;
  const diffSec = Math.floor(diffMs / 1000);
  const diffMin = Math.floor(diffSec / 60);
  const diffHour = Math.floor(diffMin / 60);

  if (diffSec < 10) return "just now";
  if (diffSec < 60) return `${diffSec}s ago`;
  if (diffMin < 60) return `${diffMin}m ago`;
  if (diffHour < 24) return `${diffHour}h ago`;

  // For older entries, show time
  return date.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });
}

// Format timestamp as simple HH:MM:SS
function formatSimpleTime(dateStr) {
  const date = new Date(dateStr);
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

// Format duration in ms to human readable
function formatDuration(ms) {
  if (ms < 0) ms = 0;
  const sec = Math.floor(ms / 1000);
  const min = Math.floor(sec / 60);
  const hrs = Math.floor(min / 60);

  if (sec < 1) return "<1s";
  if (sec < 60) return `${sec}s`;
  if (min < 60) return `${min}m ${sec % 60}s`;
  return `${hrs}h ${min % 60}m`;
}

// Toggle timeline item expansion
function toggleTimelineItem(index) {
  const items = document.querySelectorAll(".timeline-item");
  const item = items[index];
  if (item) {
    item.classList.toggle("expanded");
  }
}

async function viewContainerLogs(containerId) {
  selectedContainerId = containerId;

  // Hide chain panel, show logs panel
  document.getElementById("chain-panel").style.display = "none";
  document.getElementById("logs-panel").style.display = "block";
  document.getElementById("outputs-panel").style.display = "none";

  try {
    const res = await fetch(`${API}/containers/${containerId}/logs?tail=100`);
    const logs = await res.json();
    document.getElementById("container-logs").textContent = logs.join("");
  } catch (e) {
    console.error("Failed to fetch logs:", e);
    document.getElementById("container-logs").textContent =
      "Failed to load logs";
  }
}

async function viewContainerOutputs(containerId) {
  try {
    const res = await fetch(`${API}/outputs/${containerId}`);
    if (!res.ok) {
      alert("No outputs found for this container");
      return;
    }
    const data = await res.json();

    if (data.files.length === 0) {
      alert("No output files yet");
      return;
    }

    // If there's an index.html, open it directly
    const hasIndex = data.files.some((f) => f.name === "index.html");
    if (hasIndex) {
      window.open(`${API}/outputs/${containerId}/index.html`, "_blank");
      return;
    }

    // Otherwise open the first file
    window.open(
      `${API}/outputs/${containerId}/${data.files[0].name}`,
      "_blank",
    );
  } catch (e) {
    console.error("Failed to fetch outputs:", e);
    alert("Failed to load outputs");
  }
}

function closeOutputsPanel() {
  document.getElementById("outputs-panel").style.display = "none";
  document.getElementById("chain-panel").style.display = "block";
}

async function sendFeedback() {
  if (!selectedTaskId) {
    alert("No task selected");
    return;
  }

  const input = document.getElementById("feedback-input");
  const feedback = input.value.trim();

  if (!feedback) {
    alert("Please enter your feedback");
    return;
  }

  try {
    const res = await fetch(`${API}/tasks/${selectedTaskId}/revise`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ feedback }),
    });

    if (!res.ok) {
      const err = await res.json();
      throw new Error(err.error || "Failed to send feedback");
    }

    input.value = "";

    // Refresh the chain and containers
    selectTask(selectedTaskId);
    fetchContainers();
  } catch (e) {
    console.error("Failed to send feedback:", e);
    alert("Failed to send feedback: " + e.message);
  }
}

function formatFileSize(bytes) {
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
  return (bytes / (1024 * 1024)).toFixed(1) + " MB";
}

async function stopContainer(containerId) {
  if (!confirm("Stop this container?")) return;

  try {
    const res = await fetch(`${API}/containers/${containerId}`, {
      method: "DELETE",
    });
    if (!res.ok) {
      throw new Error("Failed to stop container");
    }
    fetchContainers();
  } catch (e) {
    console.error("Failed to stop container:", e);
    alert("Failed to stop container");
  }
}

async function openShell(containerId) {
  try {
    const res = await fetch(`${API}/containers/${containerId}/shell`);
    if (!res.ok) {
      const err = await res.json();
      throw new Error(err.error || "Failed to get shell info");
    }
    const data = await res.json();

    // Show modal with shell command
    openShellModal(data);
  } catch (e) {
    console.error("Failed to get shell info:", e);
    alert("Failed to get shell info: " + e.message);
  }
}

function viewApp(port) {
  window.open(`http://localhost:${port}`, "_blank");
}

function openShellModal(shellInfo) {
  const modal = document.getElementById("shell-modal");
  document.getElementById("shell-command").textContent =
    shellInfo.shell_command;
  document.getElementById("shell-container-name").textContent =
    shellInfo.docker_name;
  modal.style.display = "flex";
}

function closeShellModal() {
  document.getElementById("shell-modal").style.display = "none";
}

function copyShellCommand() {
  const cmd = document.getElementById("shell-command").textContent;
  navigator.clipboard.writeText(cmd).then(() => {
    const btn = document.getElementById("copy-shell-btn");
    btn.textContent = "Copied!";
    setTimeout(() => {
      btn.textContent = "Copy";
    }, 1500);
  });
}

async function submitTask(goal, automationId) {
  try {
    const body = { goal };
    if (automationId) {
      body.automation_id = automationId;
    }

    const res = await fetch(`${API}/tasks`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });

    if (!res.ok) {
      throw new Error("Failed to submit task");
    }

    const task = await res.json();
    fetchTasks();
    selectTask(task.id);
  } catch (e) {
    console.error("Failed to submit task:", e);
    alert("Failed to submit task");
  }
}

function escapeHtml(str) {
  const div = document.createElement("div");
  div.textContent = str;
  return div.innerHTML;
}

function generateShortTitle(goal) {
  const lower = goal.toLowerCase();

  if (lower.includes("2048")) return "2048";
  if (lower.includes("finance") || lower.includes("budget")) return "Finance";
  if (lower.includes("dashboard")) return "Dashboard";
  if (lower.includes("todo") || lower.includes("task")) return "Todo";
  if (lower.includes("chat")) return "Chat";
  if (lower.includes("game")) return "Game";
  if (lower.includes("api")) return "API";
  if (lower.includes("blog")) return "Blog";

  const skipWords = [
    "create",
    "build",
    "make",
    "write",
    "implement",
    "develop",
    "a",
    "an",
    "the",
  ];
  const words = goal.split(/\s+/);

  for (const word of words) {
    const clean = word.toLowerCase().replace(/[^a-z0-9]/g, "");
    if (!skipWords.includes(clean) && clean.length > 2) {
      return clean.charAt(0).toUpperCase() + clean.slice(1, 9);
    }
  }

  return "Project";
}

function formatDate(dateStr) {
  const date = new Date(dateStr);
  return date.toLocaleString();
}

// Event listeners
document.getElementById("task-form").addEventListener("submit", (e) => {
  e.preventDefault();
  const input = document.getElementById("goal");
  const automationSelect = document.getElementById("automation-select");
  const goal = input.value.trim();
  if (goal) {
    submitTask(goal, automationSelect.value || null);
    input.value = "";
    automationSelect.value = "";
  }
});

document.querySelectorAll(".tab").forEach((tab) => {
  tab.addEventListener("click", () => {
    document
      .querySelectorAll(".tab")
      .forEach((t) => t.classList.remove("active"));
    tab.classList.add("active");
    currentStatusFilter = tab.dataset.status;
    fetchTasks();
  });
});

// Automation modal event listeners (only if elements exist)
const newAutomationBtn = document.getElementById("new-automation-btn");
if (newAutomationBtn) {
  newAutomationBtn.addEventListener("click", () => openAutomationModal());
}
const cancelAutomationBtn = document.getElementById("cancel-automation");
if (cancelAutomationBtn) {
  cancelAutomationBtn.addEventListener("click", closeAutomationModal);
}
const deleteAutomationBtn = document.getElementById("delete-automation");
if (deleteAutomationBtn) {
  deleteAutomationBtn.addEventListener("click", deleteAutomation);
}
const automationForm = document.getElementById("automation-form");
if (automationForm) {
  automationForm.addEventListener("submit", saveAutomation);
}

// Close modal on backdrop click
const automationModal = document.getElementById("automation-modal");
if (automationModal) {
  automationModal.addEventListener("click", (e) => {
    if (e.target.id === "automation-modal") {
      closeAutomationModal();
    }
  });
}

// Initial load
fetchStatus().then(() => {
  fetchTasks();
  fetchContainers();
  fetchAutomations();
});

// Edit modal functions
function openEditModal(containerId, taskId, title) {
  const modal = document.getElementById("edit-modal");
  document.getElementById("edit-modal-title").textContent = `Edit ${title}`;
  document.getElementById("edit-container-id").value = containerId;
  document.getElementById("edit-task-id").value = taskId;
  document.getElementById("edit-feedback").value = "";
  modal.style.display = "flex";
}

function closeEditModal() {
  document.getElementById("edit-modal").style.display = "none";
}

async function submitEditFeedback(e) {
  e.preventDefault();

  const taskId = document.getElementById("edit-task-id").value;
  const feedback = document.getElementById("edit-feedback").value.trim();

  if (!taskId) {
    alert("No task associated with this container");
    return;
  }

  if (!feedback) {
    alert("Please describe the changes you want");
    return;
  }

  try {
    const res = await fetch(`${API}/tasks/${taskId}/revise`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ feedback }),
    });

    if (!res.ok) {
      const err = await res.json();
      throw new Error(err.error || "Failed to send feedback");
    }

    closeEditModal();
    // Refresh containers to show updated status
    fetchContainers();
  } catch (e) {
    console.error("Failed to send feedback:", e);
    alert("Failed to send feedback: " + e.message);
  }
}

// Edit modal event listeners
document
  .getElementById("cancel-edit")
  .addEventListener("click", closeEditModal);
document
  .getElementById("edit-form")
  .addEventListener("submit", submitEditFeedback);
document.getElementById("edit-modal").addEventListener("click", (e) => {
  if (e.target.id === "edit-modal") {
    closeEditModal();
  }
});

// Poll for updates (tasks/containers list only - chain uses SSE)
setInterval(() => {
  fetchStatus();
  fetchTasks();
  fetchContainers();
  // Only poll chain if SSE is not connected
  if (selectedTaskId && !chainEventSource) {
    refreshChain(selectedTaskId);
  }
  if (selectedContainerId) {
    viewContainerLogs(selectedContainerId);
  }
}, 2000);

// Lightweight chain refresh without re-establishing SSE
async function refreshChain(taskId) {
  try {
    const res = await fetch(`${API}/tasks/${taskId}/chain`);
    chainEntries = await res.json();
    renderChain(chainEntries);
  } catch (e) {
    console.error("Failed to refresh chain:", e);
  }
}
