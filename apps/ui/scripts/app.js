/*
 * UI 只能访问后端白名单 API。
 * 这些固定路径和后端路由一一对应，页面不接收用户传入的主机路径、
 * 系统命令或 QEMU 参数，避免控制面越过第一阶段边界。
 */
const api = {
  status: "/api/status",
  start: "/api/start",
  stop: "/api/stop",
  resourceConfig: "/api/resource-config",
  openLogs: "/api/open-logs-dir",
  openVolumes: "/api/open-volumes-dir",
  exportVolumes: "/api/export-volumes-data",
};

const statusBadge = document.querySelector("#statusBadge");
const statusMessage = document.querySelector("#statusMessage");
const serviceUrl = document.querySelector("#serviceUrl");
const feedback = document.querySelector("#feedback");
const resourceForm = document.querySelector("#resourceForm");
const cpuCoresInput = document.querySelector("#cpuCoresInput");
const memoryMibInput = document.querySelector("#memoryMibInput");
const buttons = {
  start: document.querySelector("#startButton"),
  stop: document.querySelector("#stopButton"),
  refresh: document.querySelector("#refreshButton"),
  openLogs: document.querySelector("#openLogsButton"),
  openVolumes: document.querySelector("#openVolumesButton"),
  exportVolumes: document.querySelector("#exportVolumesButton"),
};

function setBusy(element, busy) {
  element.disabled = busy;
}

function showFeedback(message, kind = "info") {
  feedback.textContent = message;
  feedback.dataset.kind = kind;
}

async function requestJson(path, options = {}) {
  const response = await fetch(path, {
    headers: { "Content-Type": "application/json" },
    ...options,
  });
  const body = await response.json();

  if (!response.ok) {
    throw new Error(body.message || "启动器请求失败。");
  }

  return body;
}

function renderStatus(status) {
  statusBadge.textContent = status.label;
  statusBadge.dataset.state = status.state;
  statusMessage.textContent = status.message;
  if (status.webServiceUrl) {
    serviceUrl.textContent = status.webServiceUrl;
    serviceUrl.href = status.webServiceUrl;
  }
  buttons.start.disabled = status.state === "running" || status.state === "starting";
  buttons.stop.disabled = status.state !== "running";
}

async function refreshStatus() {
  setBusy(buttons.refresh, true);
  try {
    renderStatus(await requestJson(api.status));
  } catch (error) {
    renderStatus({
      state: "failed",
      label: "连接失败",
      message: error.message,
    });
    showFeedback(error.message, "error");
  } finally {
    setBusy(buttons.refresh, false);
  }
}

async function loadResourceConfig() {
  const config = await requestJson(api.resourceConfig);
  cpuCoresInput.value = config.cpuCores;
  memoryMibInput.value = config.memoryMib;
}

async function runCommand(button, path, successMessage) {
  setBusy(button, true);
  try {
    const result = await requestJson(path, { method: "POST" });
    showFeedback(result.message || successMessage);
    await refreshStatus();
  } catch (error) {
    showFeedback(error.message, "error");
  } finally {
    setBusy(button, false);
  }
}

buttons.start.addEventListener("click", () => runCommand(buttons.start, api.start, "已提交启动命令。"));
buttons.stop.addEventListener("click", () => runCommand(buttons.stop, api.stop, "已提交停止命令。"));
buttons.refresh.addEventListener("click", refreshStatus);
buttons.openLogs.addEventListener("click", () => runCommand(buttons.openLogs, api.openLogs, "已打开日志目录。"));
buttons.openVolumes.addEventListener("click", () => runCommand(buttons.openVolumes, api.openVolumes, "已打开 volumes 目录。"));
buttons.exportVolumes.addEventListener("click", () => runCommand(buttons.exportVolumes, api.exportVolumes, "volumes 数据已导出。"));

resourceForm.addEventListener("submit", async (event) => {
  event.preventDefault();
  const submitButton = resourceForm.querySelector("button[type='submit']");
  setBusy(submitButton, true);

  try {
    const config = await requestJson(api.resourceConfig, {
      method: "PUT",
      body: JSON.stringify({
        cpuCores: Number(cpuCoresInput.value),
        memoryMib: Number(memoryMibInput.value),
      }),
    });
    cpuCoresInput.value = config.cpuCores;
    memoryMibInput.value = config.memoryMib;
    showFeedback("资源配置已保存。");
  } catch (error) {
    showFeedback(error.message, "error");
  } finally {
    setBusy(submitButton, false);
  }
});

Promise.all([refreshStatus(), loadResourceConfig()]).catch((error) => {
  showFeedback(error.message, "error");
});
