use anyhow::{anyhow, bail, Context, Result};
use std::{
    io::Read,
    process::{Child, Command, Stdio},
};

pub struct VoiceCapture {
    child: Option<Child>,
}
impl VoiceCapture {
    pub fn start() -> Result<Self> {
        let bundled = std::env::current_exe()?.with_file_name("relay-speech");
        let helper = if bundled.is_file() {
            bundled
        } else {
            std::path::PathBuf::from(env!("RELAY_SPEECH_HELPER"))
        };
        if !helper.is_file() {
            bail!("语音组件未安装，请使用完整的 Relay.app")
        }
        let child = Command::new(helper)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .context("语音输入启动失败")?;
        Ok(Self { child: Some(child) })
    }
    pub fn finish(mut self) -> Result<String> {
        let mut child = self.child.take().context("录音已经结束")?;
        drop(child.stdin.take()); // EOF releases the recording, even during a permission dialog.
        let mut output = Vec::new();
        if let Some(stdout) = child.stdout.take() {
            stdout.take(65536).read_to_end(&mut output)?;
        }
        let status = child.wait()?;
        let value: serde_json::Value =
            serde_json::from_slice(&output).context("语音识别没有返回结果")?;
        if let Some(error) = value["error"].as_str() {
            bail!("{error}")
        }
        if !status.success() {
            bail!("语音输入未完成")
        }
        value["text"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| anyhow!("语音结果无效"))
    }
}
impl Drop for VoiceCapture {
    fn drop(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}
