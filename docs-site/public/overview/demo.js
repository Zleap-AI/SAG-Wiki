const screenshots = {
  folders: ['文件夹管理界面，显示项目资料的索引状态', '文件留在原处，改动后增量更新索引。'],
  search: ['搜索「发布」后，左侧列出匹配文件，右侧高亮原文段落', '输入关键词，定位原文。无需 API Key。'],
  chat: ['根据项目资料回答发布前需要做哪些准备，答案列出三个来源', '跨文件提问，也可用 @ 指定文件。'],
  citation: ['问答引用指向「发布流程.md」，文档面板高亮显示相应段落', '点开引用，查看高亮的原文段落。'],
};

const controls = document.querySelectorAll('button[data-shot]');
const screenshot = document.getElementById('shot');
const fullShot = document.getElementById('full-shot');
const caption = document.getElementById('caption');

for (const button of controls) {
  button.addEventListener('click', () => {
    const name = button.dataset.shot;
    for (const control of controls) {
      control.setAttribute('aria-pressed', String(control === button));
    }
    const [alt, description] = screenshots[name];
    screenshot.src = '../images/product-' + name + '-cn.png';
    screenshot.alt = alt;
    fullShot.href = screenshot.src;
    fullShot.dataset.shot = name;
    caption.textContent = description;
  });
}

const video = document.getElementById('product-video');
const playVideo = document.getElementById('play-video');
const videoStatus = document.getElementById('video-status');

video.controls = false;
playVideo.hidden = false;
video.addEventListener('play', () => {
  video.controls = true;
  playVideo.hidden = true;
  videoStatus.hidden = true;
});
playVideo.addEventListener('click', async () => {
  try {
    await video.play();
    video.focus();
  } catch {
    playVideo.hidden = false;
    videoStatus.hidden = false;
  }
});
