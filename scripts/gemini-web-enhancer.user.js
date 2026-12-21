// ==UserScript==
// @name               Gemini Web Enhancer
// @name:zh            Gemini 网页增强助手
// @name:zh-CN         Gemini 网页增强助手
// @namespace          https://greasyfork.org/users/1672247
// @version            1.1.0
// @description        Enhance Gemini web experience: custom chat & input widths, adaptive tables, long-chat render optimization, conversation rail, back-to-top, pinned chat popover/inline/split sections, default model & thinking level, usage limits ring, default theme, and a draggable bilingual settings panel.
// @description:zh     增强 Gemini 网页端体验：支持对话与输入框宽度自定义、表格自适应及长对话渲染优化、侧边导航与回到顶部、置顶会话浮层/折叠/分区（置顶与最近）管理、新对话默认模型与推理强度、输入框剩余额度查看、默认页面主题，并提供可拖拽的中英双语可视化设置面板。
// @description:zh-CN  增强 Gemini 网页端体验：支持对话与输入框宽度自定义、表格自适应及长对话渲染优化、侧边导航与回到顶部、置顶会话浮层/折叠/分区（置顶与最近）管理、新对话默认模型与推理强度、输入框剩余额度查看、默认页面主题，并提供可拖拽的中英双语可视化设置面板。
// @author             AuroraGeeker
// @license            MIT
// @match              https://gemini.google.com/*
// @grant              GM_getValue
// @grant              GM_setValue
// @grant              GM_registerMenuCommand
// @grant              unsafeWindow
// @run-at             document-start
// @downloadURL https://update.greasyfork.org/scripts/610422/Gemini%20Web%20Enhancer.user.js
// @updateURL https://update.greasyfork.org/scripts/610422/Gemini%20Web%20Enhancer.meta.js
// ==/UserScript==

(function () {
    'use strict';

    if (window.__GEMINI_ENHANCER_CLEANUP__) {
        try { window.__GEMINI_ENHANCER_CLEANUP__(); } catch (_) { }
    }

    const SCRIPT_VERSION = (typeof GM_info !== 'undefined' && GM_info?.script?.version) || '1.1.0';
    const STORAGE_KEY = 'gemini_enhancer_config_v1';
    const PIN_STATE_KEY = 'gemini_enhancer_pin_collapsed';

    const DEFAULT_CONFIG = {
        wideEnabled: true,
        contentWidth: 1200,
        contentWidthUnit: 'px',
        inputWidth: 900,
        inputWidthUnit: 'px',
        tableFixEnabled: true,
        longChatOptEnabled: true,

        pinCollapseEnabled: true,
        pinDisplayMode: 'popover',
        pinDefaultMode: 'remember',
        pinPopoverDelayMs: 150,
        maxProbeAttempts: 5,
        probeCooldownMs: 500,

        modelLockEnabled: true,
        targetModelName: 'Hydrogen',
        targetThinkingLevel: 'High',

        language: 'auto',
        themeMode: 'default',
        turnNavEnabled: true,
        turnNavPosition: 'left',
        backToTopEnabled: true,
        usageWidgetEnabled: true,
        usageRingMetric: 'five_hourly',
        triggerBottomOffset: 24,
        triggerZoneWidth: 28,
        triggerZoneHeight: 96,
        livePreview: true,
    };

    const CONFIG_KEYS = Object.keys(DEFAULT_CONFIG);
    const PIN_ICON_NAMES = new Set(['keep', 'push_pin']);
    const UNPIN_ARIA_LABELS = new Set(['unpin', '取消固定', '取消置顶', 'unpin conversation', '取消固定对话']);
    const UNPIN_ARIA_RE = /^(unpin\b|取消固定|取消置顶)/;
    const PINNED_LABEL_RE = /^(固定的对话|已固定|已置顶|pinned( chat| conversation)?)$/i;
    const CONV_HREF_RE = /^(?:https:\/\/gemini\.google\.com)?(?:\/u\/\d+)?\/app\/[a-zA-Z0-9_-]+/;
    const NEW_CHAT_PATH_RE = /^(\/u\/\d+)?\/app\/?$/;
    const LEADING_VER_RE = /^\d+(?:\.\d+)?\s+/;
    const THINK_TRIGGER_RE = /thinking\s*level|思考|推理/i;
    const THINK_BTN_RE = {
        Low: /\blow\b|低/i,
        Medium: /\bmedium\b|中/i,
        High: /\bhigh\b|高/i,
    };
    const THINK_OPT_RE = {
        Low: /^(low\b|低)/i,
        Medium: /^(medium\b|中)/i,
        High: /^(high\b|高)/i,
    };
    const THEME_OPT_RE = {
        system: /^(system|系统|跟随系统|跟随系统设置)/i,
        light: /^(light|浅色|明亮)/i,
        dark: /^(dark|深色|暗色)/i,
    };
    const NEW_CHAT_BTN_SELECTOR = [
        'a[href="/app"]',
        '[data-test-id="new-chat-button"]',
        'button[aria-label*="New chat" i]',
        'button[aria-label*="新对话"]',
        'a[aria-label*="New chat" i]',
        'a[aria-label*="新对话"]',
    ].join(', ');

    const CHAT_QUERY_SEL = 'user-query, [data-test-id="user-query"]';
    const CHAT_RESPONSE_SEL = 'model-response, [data-test-id="model-response"]';
    const CHAT_TURN_SEL = `${CHAT_QUERY_SEL}, ${CHAT_RESPONSE_SEL}`;

    function isConversationHref(href) {
        return CONV_HREF_RE.test((href || '').trim());
    }

    function isElementScrollable(el) {
        if (!el || el === document.body || el === document.documentElement) return false;
        const cs = window.getComputedStyle(el);
        if (!cs || !/(auto|scroll|overlay)/.test(cs.overflowY)) return false;
        return el.clientHeight > 0;
    }

    const turnIdCache = new WeakMap();
    let lastDetectedTurnListRoot = null;

    function getTurnContainers() {
        const legacy = Array.from(document.querySelectorAll('.conversation-container'))
            .filter((el) => el.querySelector(CHAT_TURN_SEL));
        if (legacy.length) {
            lastDetectedTurnListRoot = legacy[0].parentElement || null;
            return legacy;
        }

        const queries = document.querySelectorAll('[data-test-id="user-query"]');
        if (!queries.length) {
            lastDetectedTurnListRoot = null;
            return [];
        }

        if (queries.length === 1) {
            const q = queries[0];
            let el = q.parentElement;
            let found = el || q;
            while (el && el !== document.body && el !== document.documentElement) {
                if (el.tagName === 'ARTICLE') break;
                if (el.querySelector('[data-test-id="model-response"]')) {
                    found = el;
                    // 新版单轮通常再包一层 children.length === 1 的外层 div
                    if (
                        found.parentElement
                        && found.parentElement.tagName !== 'ARTICLE'
                        && found.parentElement.children.length === 1
                    ) {
                        found = found.parentElement;
                    }
                    break;
                }
                el = el.parentElement;
            }
            lastDetectedTurnListRoot = found.parentElement || null;
            return [found];
        }

        // 多轮时取前两轮 user-query 的最近公共祖先作为轮次列表根容器
        let listRoot = queries[0].parentElement;
        const q1 = queries[1];
        while (listRoot && listRoot !== document.body && !listRoot.contains(q1)) {
            listRoot = listRoot.parentElement;
        }
        if (!listRoot || listRoot === document.body) {
            lastDetectedTurnListRoot = null;
            return [];
        }
        lastDetectedTurnListRoot = listRoot;

        const seen = new Set();
        const containers = [];
        for (let i = 0; i < queries.length; i++) {
            let el = queries[i];
            while (el.parentElement && el.parentElement !== listRoot) {
                el = el.parentElement;
            }
            if (el.parentElement === listRoot && !seen.has(el)) {
                seen.add(el);
                containers.push(el);
            }
        }
        return containers;
    }

    function getTurnId(container, allowRetryEmpty = false) {
        if (!container) return '';
        if (turnIdCache.has(container)) {
            const cached = turnIdCache.get(container);
            if (cached || !allowRetryEmpty) return cached;
        }
        let id = normalizeTurnId(container.id);
        if (!id) {
            const idEl = container.querySelector('[id^="r_"]');
            if (idEl) id = normalizeTurnId(idEl.id);
        }
        if (!id) {
            const q = container.querySelector('[data-test-id="user-query"]');
            if (q && q.id) id = normalizeTurnId(q.id);
        }
        if (!id) {
            const m = container.querySelector('[data-test-id="model-response"]');
            if (m && m.id) id = normalizeTurnId(m.id);
        }
        turnIdCache.set(container, id || '');
        return id || '';
    }

    function findChatScroller() {
        const direct = document.querySelectorAll('infinite-scroller.chat-history, [data-test-id="chat-history-container"]');
        for (const el of direct) {
            if (isElementScrollable(el)) return el;
        }

        const turn = document.querySelector(CHAT_TURN_SEL);
        if (turn) {
            let el = turn.parentElement;
            let scrollFallback = null;
            let autoFallback = null;
            while (el && el !== document.body && el !== document.documentElement) {
                const cs = window.getComputedStyle(el);
                if (cs && /(auto|scroll|overlay)/.test(cs.overflowY) && el.clientHeight > 0) {
                    if (el.scrollHeight > el.clientHeight + 80) return el;
                    // 未撑出滚动条时优先选最内层 overflowY: scroll，避免误命中外层 auto 容器
                    if (cs.overflowY === 'scroll' && !scrollFallback) scrollFallback = el;
                    else if (!autoFallback) autoFallback = el;
                }
                el = el.parentElement;
            }
            if (scrollFallback) return scrollFallback;
            if (autoFallback) return autoFallback;
        }

        const roots = document.querySelectorAll('[data-test-id="chat-app"], [data-test-id="chat-container"], chat-window');
        const SKIP_SUBTREE_SEL = 'article, [data-test-id="model-response"], [data-test-id="user-query"], message-content, code-block, pre, table';
        for (const root of roots) {
            // 浅层广度遍历布局容器（最多 5 层，跳过正文和代码块），避免长对话扫描整棵树
            const queue = [[root, 0]];
            let best = null;
            let visited = 0;
            while (queue.length && visited < 120) {
                const [el, depth] = queue.shift();
                visited++;
                if (isElementScrollable(el)) {
                    const hasTurns = Boolean(el.querySelector(CHAT_TURN_SEL));
                    const score = (hasTurns ? 1e9 : 0) + (el.scrollHeight - el.clientHeight);
                    if (!best || score > best.score) best = { el, score };
                }
                if (depth < 5) {
                    const children = el.children;
                    for (let i = 0; i < children.length; i++) {
                        const ch = children[i];
                        const tag = ch.tagName;
                        if (tag !== 'DIV' && tag !== 'MAIN' && tag !== 'SECTION') continue;
                        if (typeof ch.matches === 'function' && ch.matches(SKIP_SUBTREE_SEL)) continue;
                        queue.push([ch, depth + 1]);
                    }
                }
            }
            if (best) return best.el;
        }

        const fallback = document.querySelector('[data-test-id="chat-container"]');
        if (fallback) return fallback;
        // .base-ui-disable-scrollbar 也用于代码块滚动区，只接受包含对话轮次的容器
        const scrollContainers = document.querySelectorAll('.base-ui-disable-scrollbar');
        for (const el of scrollContainers) {
            if (el.querySelector(CHAT_TURN_SEL)) return el;
        }
        return null;
    }

    function storageGet(key, fallback) {
        try {
            if (typeof GM_getValue === 'function') {
                return GM_getValue(key, fallback);
            }
        } catch (_) {
            // 回退到 localStorage
        }
        try {
            const raw = localStorage.getItem(key);
            return raw === null ? fallback : JSON.parse(raw);
        } catch (_) {
            return fallback;
        }
    }

    function storageSet(key, value) {
        try {
            if (typeof GM_setValue === 'function') {
                GM_setValue(key, value);
                return;
            }
        } catch (_) {
            // 回退到 localStorage
        }
        try {
            localStorage.setItem(key, JSON.stringify(value));
        } catch (_) { }
    }

    function clampNum(val, min, max, fallback) {
        const n = Number(val);
        if (!Number.isFinite(n)) return fallback;
        return Math.min(max, Math.max(min, Math.round(n)));
    }

    function sanitizeConfig(raw) {
        const src = raw && typeof raw === 'object' ? raw : {};
        const contentWidthUnit = src.contentWidthUnit === '%' ? '%' : 'px';
        const inputWidthUnit = src.inputWidthUnit === '%' ? '%' : 'px';
        const pinDisplayMode = ['inline', 'popover', 'sections'].includes(src.pinDisplayMode)
            ? src.pinDisplayMode
            : DEFAULT_CONFIG.pinDisplayMode;
        const pinDefaultMode = ['remember', 'collapsed', 'expanded'].includes(src.pinDefaultMode)
            ? src.pinDefaultMode
            : DEFAULT_CONFIG.pinDefaultMode;
        const targetThinkingLevel = typeof src.targetThinkingLevel === 'string'
            ? src.targetThinkingLevel.trim().slice(0, 30)
            : DEFAULT_CONFIG.targetThinkingLevel;
        const targetModelName = typeof src.targetModelName === 'string'
            ? src.targetModelName.trim().slice(0, 60)
            : DEFAULT_CONFIG.targetModelName;
        const themeMode = ['default', 'system', 'dark', 'light'].includes(src.themeMode)
            ? src.themeMode
            : DEFAULT_CONFIG.themeMode;
        const language = ['auto', 'zh', 'en'].includes(src.language)
            ? src.language
            : DEFAULT_CONFIG.language;
        const turnNavPosition = src.turnNavPosition === 'right' ? 'right' : 'left';
        const usageRingMetric = ['five_hourly', 'weekly', 'min'].includes(src.usageRingMetric)
            ? src.usageRingMetric
            : DEFAULT_CONFIG.usageRingMetric;

        return {
            wideEnabled: typeof src.wideEnabled === 'boolean' ? src.wideEnabled : DEFAULT_CONFIG.wideEnabled,
            contentWidthUnit,
            contentWidth: contentWidthUnit === '%'
                ? clampNum(src.contentWidth, 50, 100, 85)
                : clampNum(src.contentWidth, 600, 2400, DEFAULT_CONFIG.contentWidth),
            inputWidthUnit,
            inputWidth: inputWidthUnit === '%'
                ? clampNum(src.inputWidth, 40, 100, 75)
                : clampNum(src.inputWidth, 500, 2400, DEFAULT_CONFIG.inputWidth),
            tableFixEnabled: typeof src.tableFixEnabled === 'boolean' ? src.tableFixEnabled : DEFAULT_CONFIG.tableFixEnabled,
            longChatOptEnabled: typeof src.longChatOptEnabled === 'boolean'
                ? src.longChatOptEnabled
                : DEFAULT_CONFIG.longChatOptEnabled,

            pinCollapseEnabled: typeof src.pinCollapseEnabled === 'boolean' ? src.pinCollapseEnabled : DEFAULT_CONFIG.pinCollapseEnabled,
            pinDisplayMode,
            pinDefaultMode,
            pinPopoverDelayMs: clampNum(src.pinPopoverDelayMs, 0, 1000, DEFAULT_CONFIG.pinPopoverDelayMs),
            maxProbeAttempts: clampNum(src.maxProbeAttempts, 0, 10, DEFAULT_CONFIG.maxProbeAttempts),
            probeCooldownMs: clampNum(src.probeCooldownMs, 300, 2000, DEFAULT_CONFIG.probeCooldownMs),

            modelLockEnabled: typeof src.modelLockEnabled === 'boolean' ? src.modelLockEnabled : DEFAULT_CONFIG.modelLockEnabled,
            targetModelName,
            targetThinkingLevel,

            language,
            themeMode,
            turnNavEnabled: typeof src.turnNavEnabled === 'boolean' ? src.turnNavEnabled : DEFAULT_CONFIG.turnNavEnabled,
            turnNavPosition,
            backToTopEnabled: typeof src.backToTopEnabled === 'boolean' ? src.backToTopEnabled : DEFAULT_CONFIG.backToTopEnabled,
            usageWidgetEnabled: typeof src.usageWidgetEnabled === 'boolean' ? src.usageWidgetEnabled : DEFAULT_CONFIG.usageWidgetEnabled,
            usageRingMetric,
            triggerBottomOffset: clampNum(src.triggerBottomOffset, 8, 300, DEFAULT_CONFIG.triggerBottomOffset),
            triggerZoneWidth: clampNum(src.triggerZoneWidth, 12, 80, DEFAULT_CONFIG.triggerZoneWidth),
            triggerZoneHeight: clampNum(src.triggerZoneHeight, 48, 240, DEFAULT_CONFIG.triggerZoneHeight),
            livePreview: typeof src.livePreview === 'boolean' ? src.livePreview : DEFAULT_CONFIG.livePreview,
        };
    }

    function loadConfig() {
        const saved = storageGet(STORAGE_KEY, null);
        return sanitizeConfig(saved);
    }

    function saveConfig(nextConfig) {
        const clean = sanitizeConfig(nextConfig);
        storageSet(STORAGE_KEY, clean);
        return clean;
    }

    function loadInitialPinCollapsed(cfg) {
        if (cfg.pinDefaultMode === 'collapsed') return true;
        if (cfg.pinDefaultMode === 'expanded') return false;
        return Boolean(storageGet(PIN_STATE_KEY, false));
    }

    function savePinCollapsed(collapsed) {
        storageSet(PIN_STATE_KEY, !!collapsed);
    }

    let config = loadConfig();
    let activeConfig = { ...config };

    const I18N = {
        zh: {
            fabTitle: 'Gemini 网页增强助手设置',
            modalTitle: 'Gemini 网页增强助手',
            dirtyBadge: '有未保存修改',
            closeAria: '关闭设置对话框',
            save: '保存',
            saveAndReload: '保存并刷新',
            menuCommand: '打开设置',

            tabDisplay: '对话显示',
            tabNav: '阅读导航',
            tabPin: '侧边栏',
            tabModel: '模型与额度',
            tabGeneral: '常规设置',
            tabBackup: '备份与重置',

            pinLoading: '加载普通会话...',
            pinLoadingTitle: '正在加载未置顶会话...',
            pinGroupTitle: '置顶会话',
            pinSectionPinned: '置顶',
            pinSectionRecent: '最近',
            pinShowTitle: '点击展开 {n} 条置顶会话',
            pinHideTitle: '点击收起 {n} 条置顶会话',
            pinPopoverTip: '悬停或点击查看 {n} 条置顶会话',
            pinSearchPlaceholder: '搜索置顶会话...',
            pinSearchEmpty: '没有匹配的置顶会话',
            pinClearSearch: '清空搜索',
            pinMoreAria: '更多操作',

            secWidth: '对话与输入框宽度',
            wideEnable: '开启对话扩宽',
            wideEnableDesc: '关闭后恢复官方默认窄栏',
            contentWidth: '对话内容宽度',
            contentWidthDesc: '提问气泡、AI 回复、代码块与表格的最大宽度',
            inputWidth: '聊天输入框宽度',
            inputWidthDesc: '底部聊天输入框的最大宽度',
            presetStd: '标准 900px',
            presetComfy: '舒适 1200px',
            presetWide: '宽屏 1440px',
            presetUltra: '超宽 92%',
            presetCompact: '紧凑 760px',
            presetDefault: '默认 900px',
            presetWideInput: '宽输入 1100px',
            presetMatchContent: '与内容等宽',
            tableFix: '表格宽度自适应',
            tableFixDesc: '让表格占满对话宽度，列过多时支持横向滚动',
            longChatOpt: '长对话渲染优化',
            longChatOptDesc: '自动跳过屏幕外历史轮次渲染并隔离超长代码块，显著提升长对话流畅度',

            secPin: '侧边栏置顶折叠',
            pinEnable: '启用置顶折叠',
            pinEnableDesc: '在左侧会话列表顶部添加可折叠置顶分组',
            pinDisplayMode: '置顶展示模式',
            pinDisplayModeDesc: '选择置顶会话的展开方式',
            pinModePopover: '侧边浮层卡片',
            pinModeInline: '列表内原位展开',
            pinModeSections: '分区列表（置顶 / 最近）',
            pinPopoverDelay: '悬停弹出延迟',
            pinPopoverDelayDesc: '鼠标悬停弹出卡片的延迟，值为 0 时立即弹出',
            pinMode: '默认折叠策略',
            pinModeDesc: '进入或刷新页面时的初始状态',
            pinModeRemember: '记住上次状态',
            pinModeCollapsed: '每次默认折叠',
            pinModeExpanded: '每次默认展开',
            maxProbe: '自动加载最大次数',
            maxProbeDesc: '置顶会话较多时自动加载的请求次数上限，值为 0 时关闭自动加载',
            unitTimes: '次',
            probeCooldown: '自动加载冷却间隔',
            probeCooldownDesc: '每次自动加载之间的等待间隔（300~2000ms）',

            secModel: '新对话默认模型',
            modelEnable: '新对话自动切换模型',
            modelEnableDesc: '仅在新建对话时生效，不修改历史会话；无匹配时保持默认',
            targetModel: '目标模型',
            targetModelDesc: '按关键词匹配模型名，留空则仅调节推理强度',
            targetModelPlaceholder: '如 Hydrogen / Neon / Auto',
            detectModels: '读取模型',
            detectingModels: '读取中...',
            detectNoneToast: '未找到模型切换按钮，请确认页面已加载完成',
            detectCountToast: '已读取 {n} 个模型选项',
            modelLockedTip: '该模型当前已锁定',
            modelPickTip: '设为目标模型：{name}',
            thinkingLevel: '推理强度',
            thinkingLevelDesc: '不支持推理强度的模型自动跳过',
            thinkingNotSupported: '当前所选模型不支持调节推理强度',
            thinkNone: '不修改',
            thinkLow: 'Low（快速）',
            thinkMedium: 'Medium（均衡）',
            thinkHigh: 'High（深度）',

            secLangTheme: '语言与外观',
            langLabel: '面板语言',
            langDesc: '仅控制设置面板的显示语言，页面增强元素自动跟随网页语言',
            langAuto: '跟随网页',
            themeLabel: '默认页面主题',
            themeDesc: '仍可通过官方菜单临时切换，刷新页面后恢复',
            themeDefault: '使用默认（不干预）',
            themeSystem: '强制跟随系统',
            themeDark: '强制深色',
            themeLight: '强制浅色',
            secEdge: '右下角设置入口',
            bottomOffset: '距底部距离',
            bottomOffsetDesc: '设置按钮距离页面底部的高度（8~300px）',
            zoneHeight: '边缘感应高度',
            zoneHeightDesc: '右边缘触发区高度（48~240px）',
            zoneWidth: '边缘感应宽度',
            zoneWidthDesc: '靠近右边缘触发距离（12~80px）',
            secNav: '长对话导航',
            secUsage: '用量额度',
            turnNavEnable: '对话导航条',
            turnNavEnableDesc: '在对话侧边显示圆点导航条，悬停预览内容并点击跳转',
            turnNavPos: '导航位置',
            turnNavPosDesc: '导航条停靠在对话区左侧或右侧',
            turnNavPosLeft: '左侧',
            turnNavPosRight: '右侧',
            turnPosition: '{n} / {total}',
            turnNoPrompt: '（无文字提问）',
            turnNoReply: '（暂无回复内容）',
            turnJumpTip: '点击跳转至第 {n} 轮',
            turnGroupRange: '第 {start} – {end} 轮',
            turnGroupCount: '{count} 轮对话',
            turnGroupMeta: '第 {start}–{end} 轮 · {count} 轮',
            turnGroupTip: '第 {start}–{end} 轮（共 {count} 轮），悬停查看列表',
            backToTopEnable: '回到顶部按钮',
            backToTopEnableDesc: '向下滚动一段距离后，在右下角显示回到顶部按钮',
            backToTopTitle: '回到顶部',
            usageWidgetEnable: '剩余额度显示',
            usageWidgetEnableDesc: '在模型选择器旁显示剩余额度圆环，悬停查看 5 小时与周额度',
            usageMetric: '圆环显示内容',
            usageMetricDesc: '圆环优先展示的剩余额度类型',
            usageMetric5h: '5 小时剩余额度',
            usageMetricWeekly: '周剩余额度',
            usageMetricMin: '自动（剩余较少的一项）',
            usageCardTitle: '用量额度',
            usage5hLabel: '5 小时额度',
            usageWeeklyLabel: '周额度',
            usageLeftPct: '{pct}% 剩余',
            usageResetAtRel: '{time} 重置 · {rel}',
            usageResetDone: '窗口已重置',
            usageRefreshTip: '刷新额度',
            usageOpenPageTip: '打开官方用量页面',
            usageLoading: '正在获取额度…',
            usageUpdatedJustNow: '刚刚更新',
            usageUpdatedMins: '{m} 分钟前更新',
            usageUpdatedHours: '{h} 小时前更新',
            usageSyncNeeded: '额度接口已更新，打开一次 Usage 页面可自动同步',
            usageOpenSyncBtn: '去 Usage 页面同步',
            usageUnavailable: '当前账号暂未提供额度信息',
            usageRingAria: '用量额度',
            livePreview: '实时预览',
            livePreviewDesc: '修改助手配置参数时立即预览效果，不保存直接关闭会自动还原',

            secBackup: '配置备份（JSON）',
            backupDesc: '配置存于油猴本地存储，可复制备份或粘贴导入',
            copyJson: '复制 JSON',
            importPreview: '载入配置',
            resetDefault: '恢复默认',
            resetConfirm: '再次点击确认重置',
            toastCopied: '配置 JSON 已复制到剪贴板',
            toastImported: '已载入配置，点击「保存」生效',
            toastJsonErr: 'JSON 格式有误，请检查后重试',
            toastReset: '已恢复默认，点击「保存」生效',
            toastSaved: '设置已保存并立即生效',
            toastSavedReload: '设置已保存，正在刷新页面...',
            stepDec: '减少 {n}',
            stepInc: '增加 {n}',
        },
        en: {
            fabTitle: 'Gemini Web Enhancer Settings',
            modalTitle: 'Gemini Web Enhancer',
            dirtyBadge: 'Unsaved',
            closeAria: 'Close settings dialog',
            save: 'Save',
            saveAndReload: 'Save & Reload',
            menuCommand: 'Open Settings',

            tabDisplay: 'Chat Display',
            tabNav: 'Navigation',
            tabPin: 'Sidebar',
            tabModel: 'Model & Usage',
            tabGeneral: 'General',
            tabBackup: 'Backup & Reset',

            pinLoading: 'Loading chats...',
            pinLoadingTitle: 'Loading unpinned conversations...',
            pinGroupTitle: 'Pinned',
            pinSectionPinned: 'Pinned',
            pinSectionRecent: 'Recent',
            pinShowTitle: 'Click to expand {n} pinned chats',
            pinHideTitle: 'Click to collapse {n} pinned chats',
            pinPopoverTip: 'Hover or click to view {n} pinned chats',
            pinSearchPlaceholder: 'Filter pinned chats...',
            pinSearchEmpty: 'No matching pinned chats',
            pinClearSearch: 'Clear filter',
            pinMoreAria: 'More options',

            secWidth: 'Chat & Input Width',
            wideEnable: 'Enable Wide Layout',
            wideEnableDesc: 'Disable to restore Gemini default narrow width',
            contentWidth: 'Conversation Width',
            contentWidthDesc: 'Max width for prompts, replies, code blocks, and tables',
            inputWidth: 'Chat Input Width',
            inputWidthDesc: 'Max width for the bottom chat input box',
            presetStd: 'Standard 900px',
            presetComfy: 'Comfy 1200px',
            presetWide: 'Wide 1440px',
            presetUltra: 'Full 92%',
            presetCompact: 'Compact 760px',
            presetDefault: 'Default 900px',
            presetWideInput: 'Wide 1100px',
            presetMatchContent: 'Match Content',
            tableFix: 'Adaptive Table Width',
            tableFixDesc: 'Expand tables to full chat width with horizontal scroll for wide tables',
            longChatOpt: 'Long-Chat Render Optimization',
            longChatOptDesc: 'Skip off-screen history turn rendering and isolate giant code viewers for smoother scrolling',

            secPin: 'Sidebar Pinned Collapse',
            pinEnable: 'Enable Pinned Collapse',
            pinEnableDesc: 'Add a collapsible Pinned group at the top of chat list',
            pinDisplayMode: 'Pinned Display Mode',
            pinDisplayModeDesc: 'Choose how pinned chats are shown',
            pinModePopover: 'Side Popover Card',
            pinModeInline: 'Expand Inline in List',
            pinModeSections: 'Split Sections (Pinned / Recent)',
            pinPopoverDelay: 'Hover Open Delay',
            pinPopoverDelayDesc: 'Delay before opening the card on hover; set to 0 for instant open',
            pinMode: 'Default Collapse State',
            pinModeDesc: 'Initial state when loading or reloading page',
            pinModeRemember: 'Remember last state',
            pinModeCollapsed: 'Always collapsed',
            pinModeExpanded: 'Always expanded',
            maxProbe: 'Max Auto-Load Attempts',
            maxProbeDesc: 'Max auto-load requests when many chats are pinned; set to 0 to disable',
            unitTimes: 'times',
            probeCooldown: 'Auto-Load Cooldown',
            probeCooldownDesc: 'Wait interval between auto-load requests (300–2000ms)',

            secModel: 'Default Model for New Chats',
            modelEnable: 'Auto-Switch Model on New Chat',
            modelEnableDesc: 'Applies to new chats only without changing history; keeps default if unmatched',
            targetModel: 'Target Model',
            targetModelDesc: 'Match model name by keyword; leave blank to adjust thinking level only',
            targetModelPlaceholder: 'e.g. Hydrogen / Neon / Auto',
            detectModels: 'Detect',
            detectingModels: 'Detecting...',
            detectNoneToast: 'Model picker not found yet',
            detectCountToast: 'Detected {n} model options',
            modelLockedTip: 'This model is currently locked',
            modelPickTip: 'Set target model: {name}',
            thinkingLevel: 'Thinking Level',
            thinkingLevelDesc: 'Automatically skipped if unsupported by model',
            thinkingNotSupported: 'Not supported by the selected model',
            thinkNone: 'Do not change',
            thinkLow: 'Low (Fast)',
            thinkMedium: 'Medium (Balanced)',
            thinkHigh: 'High (Thorough)',

            secLangTheme: 'Language & Appearance',
            langLabel: 'Panel Language',
            langDesc: 'Controls this settings panel only; page UI elements follow the page language',
            langAuto: 'Follow Page',
            themeLabel: 'Default Page Theme',
            themeDesc: 'Official menu changes last until page reload',
            themeDefault: 'Default (No override)',
            themeSystem: 'Force System',
            themeDark: 'Force Dark',
            themeLight: 'Force Light',
            secEdge: 'Settings Entry Trigger',
            bottomOffset: 'Bottom Offset',
            bottomOffsetDesc: 'Distance of the settings button from bottom edge (8–300px)',
            zoneHeight: 'Trigger Zone Height',
            zoneHeightDesc: 'Right-edge hover zone height (48–240px)',
            zoneWidth: 'Trigger Zone Width',
            zoneWidthDesc: 'Right-edge hover zone width (12–80px)',
            secNav: 'Conversation Navigation',
            secUsage: 'Usage Limits',
            turnNavEnable: 'Conversation Rail',
            turnNavEnableDesc: 'Side dot rail to preview turns on hover and click to jump',
            turnNavPos: 'Rail Position',
            turnNavPosDesc: 'Dock the navigation rail on the left or right side of chat',
            turnNavPosLeft: 'Left',
            turnNavPosRight: 'Right',
            turnPosition: '{n} of {total}',
            turnNoPrompt: '(No prompt text)',
            turnNoReply: '(No reply yet)',
            turnJumpTip: 'Jump to turn {n}',
            turnGroupRange: 'Turns {start} – {end}',
            turnGroupCount: '{count} turns',
            turnGroupMeta: 'Turns {start}–{end} · {count} turns',
            turnGroupTip: 'Turns {start}–{end} ({count} turns), hover to view list',
            backToTopEnable: 'Back to Top Button',
            backToTopEnableDesc: 'Show a back-to-top button at bottom-right after scrolling down',
            backToTopTitle: 'Back to top',
            usageWidgetEnable: 'Remaining Quota Ring',
            usageWidgetEnableDesc: 'Show remaining quota ring beside model picker with hover details',
            usageMetric: 'Ring Display',
            usageMetricDesc: 'Remaining quota type shown on the ring',
            usageMetric5h: '5h remaining',
            usageMetricWeekly: 'Weekly remaining',
            usageMetricMin: 'Auto (lower remaining)',
            usageCardTitle: 'Usage Limits',
            usage5hLabel: '5h limit',
            usageWeeklyLabel: 'Weekly limit',
            usageLeftPct: '{pct}% left',
            usageResetAtRel: 'Resets {time} · {rel}',
            usageResetDone: 'Window reset',
            usageRefreshTip: 'Refresh usage',
            usageOpenPageTip: 'Open Usage page',
            usageLoading: 'Loading usage…',
            usageUpdatedJustNow: 'Updated just now',
            usageUpdatedMins: 'Updated {m}m ago',
            usageUpdatedHours: 'Updated {h}h ago',
            usageSyncNeeded: 'Usage query updated. Open Usage page once to sync',
            usageOpenSyncBtn: 'Open Usage page',
            usageUnavailable: 'Usage limits not available for this account',
            usageRingAria: 'Usage limits',
            livePreview: 'Live Preview',
            livePreviewDesc: 'Preview changes as you edit settings; closing without saving reverts them',

            secBackup: 'Config Backup (JSON)',
            backupDesc: 'Stored in Tampermonkey storage, copy to back up or paste to restore',
            copyJson: 'Copy JSON',
            importPreview: 'Load Config',
            resetDefault: 'Reset',
            resetConfirm: 'Click again to reset',
            toastCopied: 'Config JSON copied to clipboard',
            toastImported: 'Config loaded — click Save to apply',
            toastJsonErr: 'Invalid JSON format',
            toastReset: 'Defaults restored — click Save to apply',
            toastSaved: 'Settings saved',
            toastSavedReload: 'Settings saved, reloading...',
            stepDec: 'Decrease by {n}',
            stepInc: 'Increase by {n}',
        },
    };

    function detectPageLanguage() {
        const htmlLang = (document.documentElement && document.documentElement.lang) || '';
        const navLang = (typeof navigator !== 'undefined'
            && (navigator.language || (Array.isArray(navigator.languages) && navigator.languages[0]))) || '';
        const raw = (htmlLang || navLang).trim().toLowerCase();
        return raw.startsWith('zh') ? 'zh' : 'en';
    }

    function detectBrowserLanguage() {
        const navLang = (typeof navigator !== 'undefined'
            && (navigator.language || (Array.isArray(navigator.languages) && navigator.languages[0]))) || '';
        const htmlLang = (document.documentElement && document.documentElement.lang) || '';
        const raw = (navLang || htmlLang).trim().toLowerCase();
        return raw.startsWith('zh') ? 'zh' : 'en';
    }

    function resolvePanelLang(lang = activeConfig.language) {
        if (lang === 'en' || lang === 'zh') return lang;
        return detectPageLanguage();
    }

    // 页面注入元素默认跟随网页语言；设置面板通过 tr() 显式传入面板语言
    function t(key, vars = null, lang = detectPageLanguage()) {
        const resolved = resolvePanelLang(lang);
        const dict = I18N[resolved] || I18N.zh;
        let str = dict[key] ?? I18N.zh[key] ?? key;
        if (vars) {
            for (const [k, v] of Object.entries(vars)) {
                str = str.replaceAll(`{${k}}`, String(v));
            }
        }
        return str;
    }

    // 对话宽度样式
    const WIDTH_STYLE_ID = 'gemini-enhancer-width-style';
    const PIN_STYLE_ID = 'gemini-enhancer-pin-style';

    function getOrCreateStyle(id) {
        let el = document.getElementById(id);
        if (!el) {
            el = document.createElement('style');
            el.id = id;
            el.setAttribute('type', 'text/css');
            (document.head || document.documentElement).appendChild(el);
        }
        return el;
    }

    function buildWideCSS(cfg) {
        // 长对话渲染优化独立于宽屏开关；只作用于整轮和超长代码滚框，不作用于单行 pre 避免 DisplayLock 卡顿
        const longChatCSS = cfg.longChatOptEnabled ? `
        /* 长对话渲染优化 */
        [data-gem-enh-turn-cv="1"] {
            content-visibility: auto !important;
            contain-intrinsic-block-size: auto 600px !important;
        }
        [data-gem-enh-strict-box="1"] {
            contain: strict !important;
        }
        ` : '';

        if (!cfg.wideEnabled) return longChatCSS;

        const tableFixCSS = cfg.tableFixEnabled ? `
        /* 表格宽屏适配（覆盖 708px 上限，表格外层由 syncWidthAnchors 标记） */
        [data-gem-enh-table-wrap="1"] {
            display: block !important;
            max-width: 100% !important;
            width: 100% !important;
            margin-inline: 0 !important;
            overflow-x: auto !important;
            box-sizing: border-box !important;
        }

        table-block,
        .table-block,
        .table-block-component {
            display: block !important;
            width: 100% !important;
            max-width: 100% !important;
            box-sizing: border-box !important;
        }

        .table-content,
        .table-block .table-content {
            display: block !important;
            width: 100% !important;
            max-width: 100% !important;
            padding-inline: 0 !important;
            padding-left: 0 !important;
            padding-right: 0 !important;
            overflow-x: auto !important;
            overflow-y: hidden !important;
            box-sizing: border-box !important;
            mask-image: none !important;
            -webkit-mask-image: none !important;
        }

        .table-content::-webkit-scrollbar-track {
            margin-inline: 0 !important;
        }

        .table-block .table-footer {
            padding-inline: 0 !important;
            padding-left: 0 !important;
            padding-right: 0 !important;
        }

        .md-content table,
        .table-content table,
        [data-test-id="model-response"] table,
        .table-content.md-content > table,
        .enable-extended-and-xl-grid .table-content > table:not(#_) {
            display: table !important;
            width: 100% !important;
            min-width: 100% !important;
            max-width: none !important;
            table-layout: auto !important;
            margin: 0 !important;
            box-sizing: border-box !important;
        }

        .md-content table th,
        .md-content table td,
        .table-content table th,
        .table-content table td,
        [data-test-id="model-response"] table th,
        [data-test-id="model-response"] table td {
            word-break: break-word !important;
            overflow-wrap: break-word !important;
        }

        /* 新版 Gemini 回复容器内的表格 */
        [data-test-id="model-response"] table {
            max-width: 100% !important;
            box-sizing: border-box !important;
        }
        [data-test-id="model-response"] table-block,
        [data-test-id="model-response"] .table-block {
            display: block !important;
            width: 100% !important;
            max-width: 100% !important;
            overflow-x: auto !important;
            box-sizing: border-box !important;
        }
        [data-test-id="model-response"] table {
            width: 100% !important;
            min-width: 100% !important;
            table-layout: auto !important;
        }
        [data-test-id="model-response"] code-block,
        [data-test-id="model-response"] .code-block {
            max-width: 100% !important;
            width: 100% !important;
        }
        ` : '';

        return `
        /* 对话主区域（提问气泡与 AI 回复共享宽度） */
        message-content,
        model-response-content,
        structured-content-container,
        .conversation-container,
        .md-content,
        user-query-content,
        user-query,
        .user-query-container,
        [data-test-id="user-query"],
        [data-test-id="model-response"],
        [data-test-id="model-response"] .md-content,
        [data-test-id="model-response"] .markdown {
            max-width: var(--gem-enh-content-width, 1200px) !important;
            width: 100% !important;
            margin-left: auto !important;
            margin-right: auto !important;
        }

        /* 新版 Gemini：解除输入框外层 660px 列宽限制（由 syncWidthAnchors 标记） */
        [data-gem-enh-input-limit] {
            max-width: var(--gem-enh-input-width, 900px) !important;
            width: 100% !important;
            margin-left: auto !important;
            margin-right: auto !important;
        }

        /* 运行时探测到的列宽限制祖先（兼容 Gemini 后续改版） */
        [data-gem-enh-content-limit] {
            max-width: var(--gem-enh-content-width, 1200px) !important;
            width: 100% !important;
            margin-left: auto !important;
            margin-right: auto !important;
        }

        .user-query-bubble-with-background,
        .user-query-bubble,
        .query-content,
        .query-text {
            max-width: 100% !important;
        }

        /* 展开 .md-content 直接子元素宽度，避免 @scope 在长对话下开销过高 */
        .enable-extended-and-xl-grid.enable-extended-and-xl-grid .md-content > :not(#_),
        .md-content > :not(#_),
        .md-content > * {
            max-width: 100% !important;
            margin-left: auto !important;
            margin-right: auto !important;
        }

        html body .enable-extended-and-xl-grid .md-content > :not(#_),
        html body .enable-extended-and-xl-grid .md-content > *,
        html body .md-content > p,
        html body .md-content > ol,
        html body .md-content > ul,
        html body .md-content > h1,
        html body .md-content > h2,
        html body .md-content > h3,
        html body .md-content > h4,
        html body .md-content > blockquote {
            max-width: 100% !important;
        }

        code-block {
            width: 100% !important;
            max-width: 100% !important;
        }

        /* 回复头尾工具栏与正文左对齐 */
        .response-container-header,
        .response-container-footer,
        .response-footer,
        thinking-overlay,
        model-thoughts {
            max-width: 100% !important;
            width: 100% !important;
            margin-left: 0 !important;
            margin-right: 0 !important;
            box-sizing: border-box !important;
        }

        message-actions {
            max-width: 100% !important;
            width: 100% !important;
        }

        ${tableFixCSS}

        /* 底部输入框 */
        .input-area-container,
        .bottom-container {
            max-width: var(--gem-enh-input-width, 900px) !important;
            width: 100% !important;
            margin-left: auto !important;
            margin-right: auto !important;
        }

        ${longChatCSS}
        `;
    }

    let lastWideSignature = '';
    let widthAnchorTimer = null;
    let hasWidthAnchorsApplied = false;
    let hasTableAnchorsApplied = false;
    let lastContentWidthVar = '';
    let lastInputWidthVar = '';
    let checkedWidthNodes = new WeakSet();
    let checkedTableRespNodes = new WeakSet();

    function isBadTableWrap(el) {
        if (!el || el === document.body || el === document.documentElement) return true;
        const tag = el.tagName;
        if (tag === 'TD' || tag === 'TH' || tag === 'TR' || tag === 'TABLE' || tag === 'TBODY' || tag === 'THEAD') return true;
        if (el.classList && (el.classList.contains('md-content') || el.classList.contains('markdown'))) return true;
        return false;
    }

    function syncWidthAnchors() {
        const contentAttr = 'data-gem-enh-content-limit';
        const inputAttr = 'data-gem-enh-input-limit';
        const tableAttr = 'data-gem-enh-table-wrap';
        if (!activeConfig || !activeConfig.wideEnabled) {
            if (!hasWidthAnchorsApplied) return;
            hasWidthAnchorsApplied = false;
            hasTableAnchorsApplied = false;
            // 标记已被移除，跳过缓存必须失效，否则重新开启宽屏时不会再补标记
            checkedWidthNodes = new WeakSet();
            checkedTableRespNodes = new WeakSet();
            document.querySelectorAll(`[${contentAttr}], [${inputAttr}], [${tableAttr}]`).forEach((el) => {
                el.removeAttribute(contentAttr);
                el.removeAttribute(inputAttr);
                el.removeAttribute(tableAttr);
            });
            return;
        }
        hasWidthAnchorsApplied = true;

        const isPxMaxWidth = (el) => {
            const mw = window.getComputedStyle(el).maxWidth || '';
            if (!mw.endsWith('px')) return 0;
            const px = parseFloat(mw);
            return px > 0 && px < 1600 ? px : 0;
        };

        // 先集中读取并收集待标记节点，避免读写交错触发回流
        const toMarkContent = new Set();
        const toMarkInput = new Set();
        const toMarkTable = new Set();
        const staleInputMarks = [];

        // 内容列宽：新版 article > div 是所有轮次的共同父容器，标记一次即可覆盖全部轮次
        let listRootMarked = false;
        const listRoot = lastDetectedTurnListRoot;
        if (listRoot && listRoot.isConnected) {
            if (listRoot.getAttribute(contentAttr) === '1') {
                listRootMarked = true;
            } else if (listRoot.tagName === 'DIV' && listRoot.parentElement && listRoot.parentElement.tagName === 'ARTICLE') {
                toMarkContent.add(listRoot);
                listRootMarked = true;
            } else if (isPxMaxWidth(listRoot)) {
                toMarkContent.add(listRoot);
                listRootMarked = true;
            }
        }

        // 回退路径：只检查尚未处理过的新轮次节点
        if (!listRootMarked) {
            const turnNodes = document.querySelectorAll('[data-test-id="model-response"], [data-test-id="user-query"]');
            for (const start of turnNodes) {
                if (checkedWidthNodes.has(start)) continue;
                checkedWidthNodes.add(start);
                let el = start.parentElement;
                let depth = 0;
                while (el && el !== document.body && el !== document.documentElement && depth < 7) {
                    const isArticleDirectDiv = el.tagName === 'DIV' && el.parentElement && el.parentElement.tagName === 'ARTICLE';
                    if (isArticleDirectDiv || el.getAttribute(contentAttr) === '1' || isPxMaxWidth(el)) {
                        if (el.getAttribute(contentAttr) !== '1') toMarkContent.add(el);
                    }
                    if (el.tagName === 'ARTICLE') break;
                    el = el.parentElement;
                    depth++;
                }
            }
        }

        // 输入框列宽锚点：已挂在当前 prompt-input 祖先链上时直接跳过
        const promptInput = document.querySelector('[data-test-id="prompt-input"]');
        if (promptInput && !checkedWidthNodes.has(promptInput) && !promptInput.closest(`[${inputAttr}]`)) {
            let el = promptInput.parentElement;
            let depth = 0;
            while (el && el !== document.body && el !== document.documentElement && depth < 14) {
                if (isPxMaxWidth(el)) toMarkInput.add(el);
                el = el.parentElement;
                depth++;
            }
            // 探测后立即入缓存，防止未命中 <1600px 时反复重查
            checkedWidthNodes.add(promptInput);
            document.querySelectorAll(`[${inputAttr}]`).forEach((node) => {
                if (!toMarkInput.has(node)) staleInputMarks.push(node);
            });
        }

        // 标记表格父容器，避免使用 :has() 选择器
        if (activeConfig.tableFixEnabled) {
            const respNodes = document.querySelectorAll('[data-test-id="model-response"], .md-content');
            if (respNodes.length) {
                // 流式输出中的最后一轮回复随时可能补出表格，不纳入跳过缓存（兼容新版 model-response 与旧版 .md-content）
                let tailResp = null;
                for (let i = respNodes.length - 1; i >= 0; i--) {
                    const node = respNodes[i];
                    if (node.classList.contains('md-content') && node.closest('[data-test-id="model-response"]')) continue;
                    tailResp = node;
                    break;
                }
                if (tailResp) checkedTableRespNodes.delete(tailResp);

                for (const resp of respNodes) {
                    if (checkedTableRespNodes.has(resp)) continue;
                    // 嵌套在 model-response 内的 .md-content 由外层一次性扫描覆盖
                    if (resp.classList.contains('md-content') && resp.closest('[data-test-id="model-response"]')) continue;
                    checkedTableRespNodes.add(resp);
                    const holders = resp.querySelectorAll('table, table-block, .table-block');
                    for (const holder of holders) {
                        const wrap = holder.parentElement;
                        if (!wrap || wrap.getAttribute(tableAttr) === '1') continue;
                        if (isBadTableWrap(wrap)) continue;
                        toMarkTable.add(wrap);
                    }
                }
            }
            hasTableAnchorsApplied = true;
        } else if (hasTableAnchorsApplied) {
            hasTableAnchorsApplied = false;
            checkedTableRespNodes = new WeakSet();
            document.querySelectorAll(`[${tableAttr}]`).forEach((el) => el.removeAttribute(tableAttr));
        }

        // 统一批量写入属性
        toMarkContent.forEach((el) => {
            if (el.getAttribute(contentAttr) !== '1') el.setAttribute(contentAttr, '1');
        });
        toMarkInput.forEach((el) => {
            if (el.getAttribute(inputAttr) !== '1') el.setAttribute(inputAttr, '1');
        });
        for (const node of staleInputMarks) node.removeAttribute(inputAttr);
        toMarkTable.forEach((el) => {
            if (el.getAttribute(tableAttr) !== '1') el.setAttribute(tableAttr, '1');
        });
    }

    function scheduleWidthAnchorSync(delay = 180) {
        if (widthAnchorTimer) return;
        widthAnchorTimer = setTimeout(() => {
            widthAnchorTimer = null;
            syncWidthAnchors();
        }, delay);
    }

    function applyWidthConfig(cfg) {
        const root = document.documentElement;
        // 值未变时不重复写 :root 变量，避免长对话下触发全页样式重算
        const nextContentVar = `${cfg.contentWidth}${cfg.contentWidthUnit}`;
        if (nextContentVar !== lastContentWidthVar) {
            lastContentWidthVar = nextContentVar;
            root.style.setProperty('--gem-enh-content-width', nextContentVar);
        }
        const nextInputVar = `${cfg.inputWidth}${cfg.inputWidthUnit}`;
        if (nextInputVar !== lastInputWidthVar) {
            lastInputWidthVar = nextInputVar;
            root.style.setProperty('--gem-enh-input-width', nextInputVar);
        }

        const sig = `${cfg.wideEnabled}|${cfg.tableFixEnabled}|${cfg.longChatOptEnabled}`;
        if (sig !== lastWideSignature) {
            lastWideSignature = sig;
            const styleEl = getOrCreateStyle(WIDTH_STYLE_ID);
            styleEl.textContent = buildWideCSS(cfg);
        }
        syncWidthAnchors();
        scheduleWidthAnchorSync(400);
    }

    // 长对话渲染优化：按轮次粒度做 content-visibility 虚拟化，并对巨型代码滚动框做布局隔离
    const turnGiantCache = new WeakMap(); // container -> { isGiant: boolean, scrollBoxes: Element[] }

    function inspectTurnGiantCode(container) {
        if (turnGiantCache.has(container)) return turnGiantCache.get(container);
        const pres = container.querySelectorAll('pre');
        const isGiant = pres.length >= 100;
        const scrollBoxes = [];
        if (isGiant) {
            // 从首个 <pre> 向上找承载 >= 100 行的代码列表，再找外层带滚动条的容器
            let cur = pres[0].parentElement;
            let linesList = null;
            while (cur && cur !== container) {
                if (!linesList && cur.children.length >= 100) linesList = cur;
                if (linesList) {
                    const oy = window.getComputedStyle(cur).overflowY;
                    if (oy === 'scroll' || oy === 'auto') {
                        scrollBoxes.push(cur);
                        break;
                    }
                }
                cur = cur.parentElement;
            }
        }
        const info = { isGiant, scrollBoxes };
        turnGiantCache.set(container, info);
        return info;
    }

    function clearLongChatRenderOpt() {
        document.querySelectorAll('[data-gem-enh-turn-cv], [data-gem-enh-strict-box]').forEach((el) => {
            el.removeAttribute('data-gem-enh-turn-cv');
            el.removeAttribute('data-gem-enh-strict-box');
        });
    }

    function syncLongChatRenderOpt(containers) {
        if (!activeConfig.longChatOptEnabled) {
            clearLongChatRenderOpt();
            return;
        }
        const n = containers.length;
        for (let i = 0; i < n; i++) {
            const el = containers[i];
            const isRecent = i >= n - 2;
            // 仅对较早的历史轮次启用 content-visibility；含超长代码块的轮次改为隔离其滚动外框
            const info = inspectTurnGiantCode(el);
            if (info.isGiant) {
                if (el.hasAttribute('data-gem-enh-turn-cv')) el.removeAttribute('data-gem-enh-turn-cv');
                for (const box of info.scrollBoxes) {
                    if (box.getAttribute('data-gem-enh-strict-box') !== '1') {
                        box.setAttribute('data-gem-enh-strict-box', '1');
                    }
                }
            } else if (!isRecent && n >= 4) {
                if (el.getAttribute('data-gem-enh-turn-cv') !== '1') {
                    el.setAttribute('data-gem-enh-turn-cv', '1');
                }
            } else if (el.hasAttribute('data-gem-enh-turn-cv')) {
                el.removeAttribute('data-gem-enh-turn-cv');
            }
        }
    }

    // 尽早写入主题存储与宽屏样式，减少首屏闪烁
    const THEME_LS_KEY = 'Bard-Color-Theme';
    const THEME_LS_MAP = {
        system: 'Bard-System-Theme',
        light: 'Bard-Light-Theme',
        dark: 'Bard-Dark-Theme',
    };

    function preApplyThemeStorage(mode) {
        const lsVal = THEME_LS_MAP[mode];
        if (!lsVal) return;
        try {
            if (localStorage.getItem(THEME_LS_KEY) !== lsVal) {
                localStorage.setItem(THEME_LS_KEY, lsVal);
            }
        } catch (_) { }
    }

    // 被动旁听会话详情接口 (hNvQHb) 与模型配置接口 (otAQ7b)，不额外发请求
    const turnTimestamps = new Map();
    const turnLocalTimestamps = new WeakMap();
    let apiModelCapabilities = [];
    let lastStreamSentAt = 0;
    let onTurnTimestampsUpdated = null;
    let onModelCapabilitiesUpdated = null;
    let teardownTimestampSniffer = null;

    function normalizeTurnId(id) {
        return typeof id === 'string' ? id.replace(/^r_/, '').trim() : '';
    }

    function iterBatchPayloads(text, rpcId, onPayload) {
        if (typeof text !== 'string' || !text.includes(rpcId)) return;
        const rpcToken = `"${rpcId}"`;
        const lines = text.split(/\r?\n/);
        for (const line of lines) {
            if (!line.includes('"wrb.fr"') || !line.includes(rpcToken)) continue;
            let outer;
            try {
                outer = JSON.parse(line);
            } catch (_) {
                continue;
            }
            if (!Array.isArray(outer)) continue;
            for (const entry of outer) {
                if (!Array.isArray(entry) || entry[0] !== 'wrb.fr' || entry[1] !== rpcId || typeof entry[2] !== 'string') {
                    continue;
                }
                let payload;
                try {
                    payload = JSON.parse(entry[2]);
                } catch (_) {
                    continue;
                }
                if (onPayload(payload) === false) return;
            }
        }
    }

    function extractTimestampsFromBatchText(text) {
        let updated = false;
        iterBatchPayloads(text, 'hNvQHb', (payload) => {
            const turns = Array.isArray(payload && payload[0]) ? payload[0] : [];
            for (const turn of turns) {
                const rawId = turn && Array.isArray(turn[0]) ? turn[0][1] : null;
                const sec = turn && Array.isArray(turn[4]) ? turn[4][0] : null;
                const shortId = normalizeTurnId(rawId);
                if (shortId && typeof sec === 'number' && sec > 1600000000 && sec < 2200000000) {
                    const ms = Math.round(sec * 1000);
                    if (turnTimestamps.get(shortId) !== ms) {
                        turnTimestamps.set(shortId, ms);
                        updated = true;
                    }
                }
            }
        });
        if (updated && typeof onTurnTimestampsUpdated === 'function') {
            onTurnTimestampsUpdated();
        }
    }

    function extractModelsFromOtAQ7b(text) {
        iterBatchPayloads(text, 'otAQ7b', (payload) => {
            // payload[24][1] 包含各模型元数据与支持的推理强度档位数组
            const policyGroup = Array.isArray(payload && payload[24]) ? payload[24][1] : null;
            if (!Array.isArray(policyGroup) || !policyGroup.length) return;

            // payload[15] 为当前账号实际可用（未锁定）的模型配置列表，[17] 对应 meta[1] 的模型家族编号
            const unlockedFamilyIds = new Set();
            const unlockedNames = new Set();
            if (Array.isArray(payload && payload[15])) {
                for (const entry of payload[15]) {
                    if (!Array.isArray(entry) || entry[15] === true) continue;
                    if (typeof entry[17] === 'number') {
                        unlockedFamilyIds.add(entry[17]);
                    }
                    for (const idx of [1, 2, 10, 19]) {
                        const nm = typeof entry[idx] === 'string' ? entry[idx].trim().toLowerCase() : '';
                        if (!nm) continue;
                        unlockedNames.add(nm);
                        const core = nm.replace(LEADING_VER_RE, '').trim();
                        if (core) unlockedNames.add(core);
                    }
                }
            }
            const hasUnlockedCatalog = unlockedFamilyIds.size > 0 || unlockedNames.size > 0;

            const parsedMap = new Map();
            for (const item of policyGroup) {
                if (!Array.isArray(item) || !Array.isArray(item[0])) continue;
                const meta = item[0];
                const nameA = typeof meta[4] === 'string' ? meta[4].trim() : '';
                const nameB = typeof meta[5] === 'string' ? meta[5].trim() : '';
                const title = typeof meta[12] === 'string' ? meta[12].trim() : '';
                if (!nameA && !nameB) continue;

                // nameB 若包含 nameA（如 "4 Neon" 包含 "Neon"），则视作完整型号名；否则 nameB 为副标题
                const label = (nameA && nameB && nameB.toLowerCase().includes(nameA.toLowerCase()))
                    ? nameB
                    : (nameA || nameB);
                const keyword = label.replace(LEADING_VER_RE, '').trim() || label;
                const dedupeKey = keyword.toLowerCase();

                const rawLevels = Array.isArray(item[1]) ? item[1] : [];
                const thinkingLevels = [];
                for (const lv of rawLevels) {
                    const lvName = Array.isArray(lv) && typeof lv[1] === 'string' ? lv[1].trim() : '';
                    if (lvName && !thinkingLevels.includes(lvName)) {
                        thinkingLevels.push(lvName);
                    }
                }

                const aliases = Array.from(new Set(
                    [label, keyword, nameA, nameB, title]
                        .map((s) => (s || '').trim().toLowerCase())
                        .filter(Boolean)
                ));

                // 锁定状态：meta[14] 为升级/权限拦截标记（如 [1, "gemini-4-carbon"]），并结合 payload[15] 可用清单兜底
                const hasUpsellGate = Array.isArray(meta[14]) && meta[14].length > 0;
                const inUnlockedList = (typeof meta[1] === 'number' && unlockedFamilyIds.has(meta[1]))
                    || aliases.some((al) => unlockedNames.has(al));
                const locked = hasUpsellGate || (hasUnlockedCatalog && !inUnlockedList);

                const existing = parsedMap.get(dedupeKey);
                if (existing) {
                    existing.locked = existing.locked && locked;
                    for (const lv of thinkingLevels) {
                        if (!existing.thinkingLevels.includes(lv)) existing.thinkingLevels.push(lv);
                    }
                    existing.supportsThinking = existing.thinkingLevels.length > 0;
                    for (const al of aliases) {
                        if (!existing.aliases.includes(al)) existing.aliases.push(al);
                    }
                    if (label.length > existing.label.length && label.toLowerCase().includes(dedupeKey)) {
                        existing.label = label;
                    }
                } else {
                    parsedMap.set(dedupeKey, {
                        label,
                        keyword,
                        locked,
                        supportsThinking: thinkingLevels.length > 0,
                        thinkingLevels,
                        aliases,
                    });
                }
            }

            const parsed = Array.from(parsedMap.values());
            if (parsed.length > 0) {
                apiModelCapabilities = parsed;
                if (typeof onModelCapabilitiesUpdated === 'function') {
                    onModelCapabilitiesUpdated();
                }
                return false;
            }
        });
    }

    function mergeDetectedModelsIntoCapabilities(detectedList) {
        if (!Array.isArray(detectedList) || !detectedList.length) return;
        const merged = detectedList.map((m) => {
            const existing = findModelCapability(m.keyword) || findModelCapability(m.label);
            const aliases = Array.from(new Set([
                ...(existing ? existing.aliases : []),
                m.label,
                m.keyword,
            ].map((s) => (s || '').trim().toLowerCase()).filter(Boolean)));
            return {
                label: m.label,
                keyword: m.keyword,
                locked: Boolean(m.locked),
                supportsThinking: existing ? existing.supportsThinking : false,
                thinkingLevels: existing ? [...existing.thinkingLevels] : [],
                aliases,
            };
        });
        apiModelCapabilities = merged;
    }

    function findModelCapability(rawName) {
        const clean = (rawName || '').trim().toLowerCase();
        if (!clean || !apiModelCapabilities.length) return null;
        const core = clean.replace(LEADING_VER_RE, '').trim();

        for (const m of apiModelCapabilities) {
            if (m.aliases.includes(clean) || (core && m.aliases.includes(core))) {
                return m;
            }
        }
        for (const m of apiModelCapabilities) {
            const labelLower = m.label.toLowerCase();
            const kwLower = m.keyword.toLowerCase();
            if (
                labelLower.includes(clean) ||
                kwLower.includes(clean) ||
                (core.length >= 2 && (labelLower.includes(core) || kwLower.includes(core)))
            ) {
                return m;
            }
        }
        return null;
    }

    // 用量额度查询与本地缓存（被动嗅探 /usage 更新签名）
    const nativeFetch = typeof window.fetch === 'function' ? window.fetch.bind(window) : null;
    const USAGE_CACHE_KEY = 'gemini_enhancer_usage_cache_v1';
    const USAGE_QUERY_KEY = 'gemini_enhancer_usage_query_v1';
    const USAGE_CACHE_TTL_MS = 4 * 60 * 1000;
    const USAGE_POST_SEND_THROTTLE_MS = 60 * 1000;
    const USAGE_MANUAL_COOLDOWN_MS = 5 * 1000;
    const DEFAULT_USAGE_QUERY_SIGNATURE = '2/5lDNmBrHIZkSoin7wYb4bP/STTnKMgWgTsrorauoKeg=';
    const DEFAULT_USAGE_QUERY_VARIABLES = JSON.stringify({
        includeUsageLimits: true,
        g1Request: {
            entrypoints: [
                'GEMINI_USAGE_SETTINGS_UPGRADE_BANNER',
                'GEMINI_USAGE_SETTINGS_AI_CREDITS_UPSELL_CARD',
                'GEMINI_USAGE_SETTINGS_UPGRADE_AND_CREDITS_BANNER',
            ],
        },
        workspaceRequest: {
            recommendationsForSurfaceRequests: [{
                recommendationSurface: {
                    rpOnramp: 'GEMINI_CHAT_USAGE_LIMITS_UPSELL',
                    version: '1',
                },
                maxRecommendationCount: 1,
            }],
        },
    });

    let usageData = null;
    let usageStatus = 'idle'; // idle | loading | ready | unavailable | sync_needed
    let usageFetchInFlight = null;
    let lastUsageFetchAt = 0;
    let lastManualUsageRefreshAt = 0;
    let usagePostSendTimer = null;
    let onUsageStateUpdated = null;

    function getAccountUrlPrefix() {
        const m = (window.location.pathname || '').match(/^(\/u\/\d+)(?:\/|$)/);
        return m ? m[1] : '';
    }

    function readUsageCacheForAccount() {
        const prefix = getAccountUrlPrefix() || 'default';
        const all = storageGet(USAGE_CACHE_KEY, null);
        if (!all || typeof all !== 'object') return null;
        const entry = all[prefix];
        return entry && typeof entry === 'object' ? entry : null;
    }

    function writeUsageCacheForAccount(data) {
        const prefix = getAccountUrlPrefix() || 'default';
        const prev = storageGet(USAGE_CACHE_KEY, null);
        const all = prev && typeof prev === 'object' ? { ...prev } : {};
        all[prefix] = data;
        storageSet(USAGE_CACHE_KEY, all);
    }

    function isUsageCacheFresh(entry) {
        if (!entry || !Number.isFinite(entry.fetchedAt)) return false;
        const now = Date.now();
        if (now - entry.fetchedAt > USAGE_CACHE_TTL_MS) return false;
        const pools = [entry.fiveHourly, entry.weekly];
        for (const p of pools) {
            if (p && p.refreshesAt) {
                const resetMs = Date.parse(p.refreshesAt);
                if (Number.isFinite(resetMs) && resetMs > entry.fetchedAt && resetMs <= now) {
                    return false;
                }
            }
        }
        return true;
    }

    function readUsageQuerySpec() {
        const saved = storageGet(USAGE_QUERY_KEY, null);
        if (saved && typeof saved.signature === 'string' && saved.signature && typeof saved.variables === 'string' && saved.variables) {
            return saved;
        }
        return {
            signature: DEFAULT_USAGE_QUERY_SIGNATURE,
            variables: DEFAULT_USAGE_QUERY_VARIABLES,
        };
    }

    function captureUsageQuerySpecFromUrl(rawUrl) {
        try {
            const parsedUrl = new URL(rawUrl, window.location.origin);
            const sig = parsedUrl.searchParams.get('query_signature');
            const vars = parsedUrl.searchParams.get('variables');
            if (!sig || !vars || !vars.includes('includeUsageLimits')) return;
            const prev = readUsageQuerySpec();
            if (prev.signature !== sig || prev.variables !== vars) {
                storageSet(USAGE_QUERY_KEY, { signature: sig, variables: vars });
            }
        } catch (_) { }
    }

    function parseUsageGraphqlResponse(text) {
        if (typeof text !== 'string' || !text.trim()) return { ok: false, reason: 'empty' };
        let clean = text.trim();
        if (clean.startsWith(")]}'")) {
            clean = clean.slice(clean.indexOf('\n') + 1).trim();
        }
        let parsed;
        try {
            parsed = JSON.parse(clean);
        } catch (_) {
            return { ok: false, reason: 'json' };
        }
        const chunks = Array.isArray(parsed) ? parsed : [parsed];
        for (const chunk of chunks) {
            if (!chunk || typeof chunk !== 'object') continue;
            if (Array.isArray(chunk.errors) && chunk.errors.length && !chunk.data) {
                return { ok: false, reason: 'graphql_error' };
            }
            const viewer = chunk.data && chunk.data.viewer;
            if (!viewer) continue;

            const gates = viewer.status && viewer.status.featureGates;
            const canSee = gates && typeof gates.canSeeUsageLimits === 'boolean'
                ? gates.canSeeUsageLimits
                : true;
            const info = viewer.if_can_see_usage_limits
                && viewer.if_can_see_usage_limits.rpcs
                && viewer.if_can_see_usage_limits.rpcs.getUsageInfo;

            if (!canSee) {
                return {
                    ok: true,
                    data: {
                        fetchedAt: Date.now(),
                        canSeeUsageLimits: false,
                        subscriptionTier: '',
                        fiveHourly: null,
                        weekly: null,
                    },
                };
            }

            if (info && Array.isArray(info.pools)) {
                let fiveHourly = null;
                let weekly = null;
                for (const pool of info.pools) {
                    if (!pool || typeof pool !== 'object') continue;
                    const rawUsed = Number(pool.percentageUsed);
                    if (!Number.isFinite(rawUsed)) continue;
                    const usedPct = Math.min(100, Math.max(0, Math.round(rawUsed * 100)));
                    const item = {
                        usedPct,
                        leftPct: 100 - usedPct,
                        refreshesAt: (pool.gxu && typeof pool.gxu.windowRefreshesAt === 'string')
                            ? pool.gxu.windowRefreshesAt
                            : '',
                    };
                    if (pool.poolType === 'GXU_FIVE_HOURLY') fiveHourly = item;
                    else if (pool.poolType === 'GXU_WEEKLY') weekly = item;
                }
                if (fiveHourly || weekly) {
                    return {
                        ok: true,
                        data: {
                            fetchedAt: Date.now(),
                            canSeeUsageLimits: true,
                            subscriptionTier: typeof info.subscriptionTier === 'string' ? info.subscriptionTier : '',
                            fiveHourly,
                            weekly,
                        },
                    };
                }
            }
        }
        return { ok: false, reason: 'missing' };
    }

    function applyParsedUsageData(data) {
        usageData = data;
        usageStatus = data.canSeeUsageLimits === false ? 'unavailable' : 'ready';
        lastUsageFetchAt = data.fetchedAt || Date.now();
        writeUsageCacheForAccount(data);
        if (typeof onUsageStateUpdated === 'function') {
            onUsageStateUpdated();
        }
    }

    function handleSniffedUsageGraphql(url, text) {
        const res = parseUsageGraphqlResponse(text);
        if (res.ok && res.data) {
            captureUsageQuerySpecFromUrl(url);
            applyParsedUsageData(res.data);
        }
    }

    function fetchUsageInfo({ force = false, manual = false } = {}) {
        if (!activeConfig.usageWidgetEnabled) return Promise.resolve(usageData);

        const now = Date.now();
        if (manual && now - lastManualUsageRefreshAt < USAGE_MANUAL_COOLDOWN_MS) {
            return Promise.resolve(usageData);
        }
        if (!force) {
            const cached = readUsageCacheForAccount();
            if (isUsageCacheFresh(cached)) {
                usageData = cached;
                usageStatus = cached.canSeeUsageLimits === false ? 'unavailable' : 'ready';
                lastUsageFetchAt = cached.fetchedAt;
                if (typeof onUsageStateUpdated === 'function') onUsageStateUpdated();
                return Promise.resolve(usageData);
            }
        }
        if (usageFetchInFlight) return usageFetchInFlight;

        if (manual) lastManualUsageRefreshAt = now;
        usageStatus = 'loading';
        if (typeof onUsageStateUpdated === 'function') onUsageStateUpdated();

        const spec = readUsageQuerySpec();
        const prefix = getAccountUrlPrefix();
        const reqUrl = `${prefix}/_/BardChatUi/graphql/schemas/GEMINI_WEB_GRAPHQL/executeQuery?query_signature=${encodeURIComponent(spec.signature)}&variables=${encodeURIComponent(spec.variables)}`;

        usageFetchInFlight = (nativeFetch || window.fetch)(reqUrl, {
            method: 'GET',
            credentials: 'include',
            headers: { accept: 'application/json' },
        })
            .then((res) => {
                if (!res.ok) throw new Error(`HTTP ${res.status}`);
                return res.text();
            })
            .then((text) => {
                const parsed = parseUsageGraphqlResponse(text);
                if (parsed.ok && parsed.data) {
                    applyParsedUsageData(parsed.data);
                    return parsed.data;
                }
                usageStatus = parsed.reason === 'graphql_error' ? 'sync_needed' : (usageData ? 'ready' : 'sync_needed');
                if (typeof onUsageStateUpdated === 'function') onUsageStateUpdated();
                return usageData;
            })
            .catch(() => {
                usageStatus = usageData ? 'ready' : 'sync_needed';
                if (typeof onUsageStateUpdated === 'function') onUsageStateUpdated();
                return usageData;
            })
            .finally(() => {
                usageFetchInFlight = null;
            });

        return usageFetchInFlight;
    }

    function scheduleUsageRefreshAfterSend() {
        if (!activeConfig.usageWidgetEnabled) return;
        if (usagePostSendTimer) {
            clearTimeout(usagePostSendTimer);
            usagePostSendTimer = null;
        }
        usagePostSendTimer = setTimeout(() => {
            usagePostSendTimer = null;
            if (!activeConfig.usageWidgetEnabled) return;
            if (Date.now() - lastUsageFetchAt < USAGE_POST_SEND_THROTTLE_MS) return;
            fetchUsageInfo({ force: true });
        }, 4500);
    }

    function shouldSniffUrl(url) {
        return url.includes('hNvQHb')
            || url.includes('otAQ7b')
            || (url.includes('GEMINI_WEB_GRAPHQL/executeQuery') && url.includes('includeUsageLimits'));
    }

    function dispatchBatchSniff(url, text) {
        if (url.includes('hNvQHb')) {
            if (text.length > 80000) {
                // 大响应同步 JSON.parse 会阻塞水合，空闲时再解析
                const run = () => extractTimestampsFromBatchText(text);
                if (typeof requestIdleCallback === 'function') {
                    requestIdleCallback(run, { timeout: 2000 });
                } else {
                    setTimeout(run, 600);
                }
            } else {
                extractTimestampsFromBatchText(text);
            }
        }
        if (url.includes('otAQ7b')) extractModelsFromOtAQ7b(text);
        if (url.includes('GEMINI_WEB_GRAPHQL/executeQuery') && url.includes('includeUsageLimits')) {
            handleSniffedUsageGraphql(url, text);
        }
    }

    function installTurnTimestampSniffer() {
        const pageWin = typeof unsafeWindow !== 'undefined' ? unsafeWindow : window;
        let origFetch = null;
        let origXhrOpen = null;
        let origXhrSend = null;
        const xhrUrls = new WeakMap();

        try {
            if (typeof pageWin.fetch === 'function') {
                origFetch = pageWin.fetch;
                pageWin.fetch = function (input, init) {
                    const url = typeof input === 'string'
                        ? input
                        : (input && typeof input.url === 'string' ? input.url : '');
                    const isStream = url.includes('StreamGenerate');
                    const isSniff = shouldSniffUrl(url);
                    // 非目标请求直接透传
                    if (!isStream && !isSniff) return origFetch.apply(this, arguments);
                    if (isStream) {
                        lastStreamSentAt = Date.now();
                    }
                    const promise = origFetch.apply(this, arguments);
                    if (isSniff && promise && typeof promise.then === 'function') {
                        promise.then((res) => {
                            try {
                                if (res && typeof res.clone === 'function') {
                                    res.clone().text().then((txt) => dispatchBatchSniff(url, txt)).catch(() => { });
                                }
                            } catch (_) { }
                        }).catch(() => { });
                    }
                    if (isStream && promise && typeof promise.finally === 'function') {
                        promise.finally(() => {
                            scheduleUsageRefreshAfterSend();
                            // 流式结束后补检一次表格标记
                            if (activeConfig.wideEnabled && activeConfig.tableFixEnabled) scheduleWidthAnchorSync(400);
                        });
                    }
                    return promise;
                };
            }
        } catch (_) { }

        try {
            const XHR = pageWin.XMLHttpRequest;
            if (XHR && XHR.prototype) {
                origXhrOpen = XHR.prototype.open;
                origXhrSend = XHR.prototype.send;
                XHR.prototype.open = function (method, url) {
                    try {
                        xhrUrls.set(this, typeof url === 'string' ? url : String(url || ''));
                    } catch (_) { }
                    return origXhrOpen.apply(this, arguments);
                };
                XHR.prototype.send = function () {
                    try {
                        const url = xhrUrls.get(this) || '';
                        const isStream = url.includes('StreamGenerate');
                        const isSniff = shouldSniffUrl(url);
                        // 非目标请求直接透传
                        if (!isStream && !isSniff) return origXhrSend.apply(this, arguments);
                        if (isStream) {
                            lastStreamSentAt = Date.now();
                            this.addEventListener('loadend', () => {
                                scheduleUsageRefreshAfterSend();
                                if (activeConfig.wideEnabled && activeConfig.tableFixEnabled) scheduleWidthAnchorSync(400);
                            }, { once: true });
                        }
                        if (isSniff) {
                            this.addEventListener('load', function () {
                                try {
                                    if (typeof this.responseText === 'string') {
                                        dispatchBatchSniff(url, this.responseText);
                                    }
                                } catch (_) { }
                            }, { once: true });
                        }
                    } catch (_) { }
                    return origXhrSend.apply(this, arguments);
                };
            }
        } catch (_) { }

        teardownTimestampSniffer = () => {
            if (usagePostSendTimer) {
                clearTimeout(usagePostSendTimer);
                usagePostSendTimer = null;
            }
            try {
                if (origFetch && pageWin.fetch) pageWin.fetch = origFetch;
                const XHR = pageWin.XMLHttpRequest;
                if (XHR && XHR.prototype) {
                    if (origXhrOpen) XHR.prototype.open = origXhrOpen;
                    if (origXhrSend) XHR.prototype.send = origXhrSend;
                }
            } catch (_) { }
            teardownTimestampSniffer = null;
        };
    }

    const ZH_WEEKDAYS = ['周日', '周一', '周二', '周三', '周四', '周五', '周六'];
    const EN_WEEKDAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
    const EN_MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

    function formatTurnTime(ms) {
        if (!Number.isFinite(ms) || ms <= 0) return '';
        const d = new Date(ms);
        if (Number.isNaN(d.getTime())) return '';
        const now = new Date();
        const pad = (n) => String(n).padStart(2, '0');
        const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
        const sameYear = d.getFullYear() === now.getFullYear();
        const sameDay = sameYear && d.getMonth() === now.getMonth() && d.getDate() === now.getDate();
        if (sameDay) return hm;
        const md = `${pad(d.getMonth() + 1)}-${pad(d.getDate())}`;
        if (sameYear) return `${md} ${hm}`;
        return `${d.getFullYear()}-${md} ${hm}`;
    }

    function formatTurnHM(ms) {
        if (!Number.isFinite(ms) || ms <= 0) return '';
        const d = new Date(ms);
        if (Number.isNaN(d.getTime())) return '';
        const pad = (n) => String(n).padStart(2, '0');
        return `${pad(d.getHours())}:${pad(d.getMinutes())}`;
    }

    function formatGroupTimeRange(startMs, endMs, lang = detectPageLanguage()) {
        if (!Number.isFinite(startMs) || startMs <= 0) return '';
        const s = new Date(startMs);
        if (Number.isNaN(s.getTime())) return '';
        const e = (Number.isFinite(endMs) && endMs > 0) ? new Date(endMs) : s;
        const now = new Date();
        const pad = (n) => String(n).padStart(2, '0');
        const sHM = `${pad(s.getHours())}:${pad(s.getMinutes())}`;
        const eHM = `${pad(e.getHours())}:${pad(e.getMinutes())}`;
        const sameYearNow = s.getFullYear() === now.getFullYear() && e.getFullYear() === now.getFullYear();
        const sameDay = s.getFullYear() === e.getFullYear()
            && s.getMonth() === e.getMonth()
            && s.getDate() === e.getDate();

        const effectiveLang = resolvePanelLang(lang);
        if (effectiveLang === 'en') {
            if (sameDay) {
                const yr = sameYearNow ? '' : `, ${s.getFullYear()}`;
                const dateStr = `${EN_MONTHS[s.getMonth()]} ${s.getDate()}${yr}, ${EN_WEEKDAYS[s.getDay()]}`;
                return sHM === eHM ? `${dateStr}, ${sHM}` : `${dateStr}, ${sHM} – ${eHM}`;
            }
            if (sameYearNow) {
                return `${EN_MONTHS[s.getMonth()]} ${s.getDate()} ${sHM} – ${EN_MONTHS[e.getMonth()]} ${e.getDate()} ${eHM}`;
            }
            return `${s.getFullYear()}-${pad(s.getMonth() + 1)}-${pad(s.getDate())} ${sHM} – ${e.getFullYear()}-${pad(e.getMonth() + 1)}-${pad(e.getDate())} ${eHM}`;
        }

        if (sameDay) {
            const yr = sameYearNow ? '' : `${s.getFullYear()}年`;
            const dateStr = `${yr}${s.getMonth() + 1}月${s.getDate()}日${ZH_WEEKDAYS[s.getDay()]}`;
            return sHM === eHM ? `${dateStr}, ${sHM}` : `${dateStr}, ${sHM} – ${eHM}`;
        }
        if (sameYearNow) {
            return `${s.getMonth() + 1}月${s.getDate()}日 ${sHM} – ${e.getMonth() + 1}月${e.getDate()}日 ${eHM}`;
        }
        return `${s.getFullYear()}-${pad(s.getMonth() + 1)}-${pad(s.getDate())} ${sHM} – ${e.getFullYear()}-${pad(e.getMonth() + 1)}-${pad(e.getDate())} ${eHM}`;
    }

    function formatUsageResetText(isoStr, lang = detectPageLanguage()) {
        if (!isoStr) return '';
        const ms = Date.parse(isoStr);
        if (!Number.isFinite(ms)) return '';
        const effectiveLang = resolvePanelLang(lang);
        const nowMs = Date.now();
        const diffMs = ms - nowMs;
        if (diffMs <= 0) {
            return t('usageResetDone', null, effectiveLang);
        }
        const d = new Date(ms);
        const now = new Date(nowMs);
        const pad = (n) => String(n).padStart(2, '0');
        const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
        const sameYear = d.getFullYear() === now.getFullYear();
        const sameDay = sameYear && d.getMonth() === now.getMonth() && d.getDate() === now.getDate();

        let timeStr;
        if (sameDay) {
            timeStr = hm;
        } else if (sameYear) {
            timeStr = effectiveLang === 'en'
                ? `${EN_MONTHS[d.getMonth()]} ${d.getDate()}, ${hm}`
                : `${d.getMonth() + 1}月${d.getDate()}日 ${hm}`;
        } else {
            timeStr = `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())} ${hm}`;
        }

        const totalMins = Math.max(1, Math.round(diffMs / 60000));
        let relStr;
        if (totalMins < 60) {
            relStr = effectiveLang === 'en' ? `in ${totalMins}m` : `${totalMins}分钟后`;
        } else if (totalMins < 1440) {
            const h = Math.floor(totalMins / 60);
            const m = totalMins % 60;
            relStr = effectiveLang === 'en'
                ? (m > 0 ? `in ${h}h ${m}m` : `in ${h}h`)
                : (m > 0 ? `${h}小时${m}分后` : `${h}小时后`);
        } else {
            const days = Math.floor(totalMins / 1440);
            const h = Math.floor((totalMins % 1440) / 60);
            relStr = effectiveLang === 'en'
                ? (h > 0 ? `in ${days}d ${h}h` : `in ${days}d`)
                : (h > 0 ? `${days}天${h}小时后` : `${days}天后`);
        }
        return t('usageResetAtRel', { time: timeStr, rel: relStr }, effectiveLang);
    }

    function formatUsageUpdatedText(fetchedAt, lang = detectPageLanguage()) {
        if (!Number.isFinite(fetchedAt) || fetchedAt <= 0) return '';
        const mins = Math.floor((Date.now() - fetchedAt) / 60000);
        if (mins < 1) return t('usageUpdatedJustNow', null, lang);
        if (mins < 60) return t('usageUpdatedMins', { m: mins }, lang);
        const hours = Math.floor(mins / 60);
        return t('usageUpdatedHours', { h: hours }, lang);
    }

    installTurnTimestampSniffer();
    preApplyThemeStorage(activeConfig.themeMode);
    applyWidthConfig(activeConfig);

    // 侧边栏置顶会话管理
    const PIN_TOGGLE_ID = 'gemini-pin-group-toggle';
    const PIN_SECTION_ID = 'gemini-pinned-section';
    const PIN_CSS = `
        @keyframes gemini-pin-spin {
            to { transform: rotate(360deg); }
        }
        .gemini-pin-group-btn {
            display: flex !important;
            align-items: center !important;
            gap: 8px !important;
            width: 100% !important;
            height: 32px !important;
            padding: 0 8px !important;
            margin: 0 0 2px 0 !important;
            border: none !important;
            border-radius: 9999px !important;
            background: transparent !important;
            color: var(--gem-sys-color--on-surface-variant, #c4c7c5) !important;
            font-size: 13px !important;
            font-weight: 500 !important;
            font-family: "Google Sans Flex", "Google Sans", "Helvetica Neue", "PingFang SC", "Microsoft YaHei", sans-serif !important;
            cursor: pointer !important;
            user-select: none !important;
            box-sizing: border-box !important;
            text-align: left !important;
            outline: none !important;
            transition: background 0.16s ease, color 0.16s ease !important;
        }
        .gemini-pin-group-btn.is-empty {
            display: none !important;
        }
        .gemini-pin-group-btn:hover {
            background: rgba(255, 255, 255, 0.08) !important;
            color: var(--gem-sys-color--on-surface, #e3e3e3) !important;
        }
        body:not(.dark-theme) .gemini-pin-group-btn {
            color: #5f6368 !important;
        }
        body:not(.dark-theme) .gemini-pin-group-btn:hover {
            background: rgba(0, 0, 0, 0.06) !important;
            color: #1f1f1f !important;
        }
        .gemini-pin-icon {
            display: inline-flex !important;
            align-items: center !important;
            justify-content: center !important;
            width: 16px !important;
            height: 16px !important;
            flex-shrink: 0 !important;
            color: inherit !important;
            opacity: 0.85 !important;
            transition: color 0.16s ease, opacity 0.16s ease !important;
        }
        .gemini-pin-group-btn.is-collapsed .gemini-pin-icon {
            color: var(--gem-sys-color--primary, #a8c7fa) !important;
            opacity: 1 !important;
        }
        body:not(.dark-theme) .gemini-pin-group-btn.is-collapsed .gemini-pin-icon {
            color: #1a73e8 !important;
        }
        .gemini-pin-text {
            line-height: 1 !important;
            white-space: nowrap !important;
            overflow: hidden !important;
            text-overflow: ellipsis !important;
        }
        .gemini-pin-badge {
            font-size: 11px !important;
            font-weight: 500 !important;
            line-height: 16px !important;
            padding: 0 6px !important;
            border-radius: 9999px !important;
            background: rgba(255, 255, 255, 0.07) !important;
            color: var(--gem-sys-color--on-surface-variant, #9aa0a6) !important;
            font-variant-numeric: tabular-nums !important;
            flex-shrink: 0 !important;
            transition: background 0.16s ease, color 0.16s ease !important;
        }
        .gemini-pin-badge:empty {
            display: none !important;
        }
        .gemini-pin-group-btn.is-collapsed .gemini-pin-badge {
            background: rgba(168, 199, 250, 0.14) !important;
            color: var(--gem-sys-color--primary, #a8c7fa) !important;
        }
        body:not(.dark-theme) .gemini-pin-badge {
            background: rgba(0, 0, 0, 0.06) !important;
            color: #5f6368 !important;
        }
        body:not(.dark-theme) .gemini-pin-group-btn.is-collapsed .gemini-pin-badge {
            background: rgba(26, 115, 232, 0.1) !important;
            color: #1a73e8 !important;
        }
        .gemini-pin-chevron {
            margin-left: auto !important;
            display: inline-flex !important;
            align-items: center !important;
            justify-content: center !important;
            width: 16px !important;
            height: 16px !important;
            flex-shrink: 0 !important;
            opacity: 0.7 !important;
            transform: rotate(0deg) !important;
            transition: transform 0.2s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.16s ease !important;
        }
        .gemini-pin-group-btn:hover .gemini-pin-chevron {
            opacity: 1 !important;
        }
        .gemini-pin-group-btn.is-collapsed .gemini-pin-chevron {
            transform: rotate(-90deg) !important;
        }
        .gemini-pin-group-btn.is-popover-open {
            background: rgba(255, 255, 255, 0.08) !important;
            color: var(--gem-sys-color--on-surface, #e3e3e3) !important;
        }
        body:not(.dark-theme) .gemini-pin-group-btn.is-popover-open {
            background: rgba(0, 0, 0, 0.06) !important;
            color: #1f1f1f !important;
        }
        .gemini-pin-group-btn.is-popover-open .gemini-pin-chevron {
            opacity: 1 !important;
            transform: rotate(-90deg) translateY(2px) !important;
        }
        .gemini-pin-spinner {
            display: none !important;
            margin-left: auto !important;
            width: 12px !important;
            height: 12px !important;
            border: 1.5px solid rgba(168, 199, 250, 0.28) !important;
            border-top-color: var(--gem-sys-color--primary, #a8c7fa) !important;
            border-radius: 50% !important;
            animation: gemini-pin-spin 0.75s linear infinite !important;
            flex-shrink: 0 !important;
        }
        body:not(.dark-theme) .gemini-pin-spinner {
            border-color: rgba(26, 115, 232, 0.22) !important;
            border-top-color: #1a73e8 !important;
        }
        .gemini-pin-group-btn.is-probing .gemini-pin-chevron {
            display: none !important;
        }
        .gemini-pin-group-btn.is-probing .gemini-pin-spinner {
            display: inline-block !important;
        }
        body.gemini-hide-pinned:not(.gemini-pin-popover-mode) [data-gemini-pinned="true"]:not([data-gemini-menu-anchor="true"]),
        body.gemini-hide-pinned.gemini-pin-popover-mode [data-gemini-pinned="true"]:not([data-gemini-pinned-active="true"]):not([data-gemini-menu-anchor="true"]) {
            display: none !important;
        }
        body.gemini-hide-pinned [data-gemini-pinned="true"][data-gemini-menu-anchor="true"] {
            position: fixed !important;
            opacity: 0 !important;
            pointer-events: none !important;
            z-index: -1 !important;
        }
        body.gemini-hide-pinned.gemini-pin-popover-mode [data-gemini-pinned="true"][data-gemini-pinned-active="true"] {
            margin-bottom: 6px !important;
            padding-bottom: 6px !important;
            border-bottom: 1px solid rgba(255, 255, 255, 0.08) !important;
        }
        body:not(.dark-theme).gemini-hide-pinned.gemini-pin-popover-mode [data-gemini-pinned="true"][data-gemini-pinned-active="true"] {
            border-bottom-color: rgba(0, 0, 0, 0.08) !important;
        }
        body:not(.gemini-hide-pinned):not(.gemini-probing):not(.gemini-pin-sections-mode) [data-gemini-pinned-last="true"] {
            margin-bottom: 6px !important;
            padding-bottom: 6px !important;
            border-bottom: 1px solid rgba(255, 255, 255, 0.08) !important;
        }
        body:not(.dark-theme):not(.gemini-hide-pinned):not(.gemini-probing):not(.gemini-pin-sections-mode) [data-gemini-pinned-last="true"] {
            border-bottom-color: rgba(0, 0, 0, 0.08) !important;
        }
        /* 分区列表模式（独立 Pinned 分区 + 原 All 改名为 Recent） */
        body.gemini-pin-sections-mode #${PIN_TOGGLE_ID} {
            display: none !important;
        }
        #${PIN_SECTION_ID} {
            display: none !important;
            width: 100% !important;
            margin: 0 0 12px 0 !important;
            padding: 0 !important;
            box-sizing: border-box !important;
            font-family: "Google Sans Flex", "Google Sans", "Helvetica Neue", "PingFang SC", "Microsoft YaHei", sans-serif !important;
        }
        body.gemini-pin-sections-mode #${PIN_SECTION_ID}:not(.is-empty) {
            display: block !important;
        }
        #${PIN_SECTION_ID}.is-collapsed,
        #${PIN_SECTION_ID}.is-inside-list {
            margin: 0 0 4px 0 !important;
        }
        .gemini-pin-sec-header {
            display: flex !important;
            align-items: center !important;
            gap: 6px !important;
            width: 100% !important;
            height: 32px !important;
            padding: 0 12px 0 16px !important;
            margin: 0 !important;
            border: none !important;
            border-radius: 0 !important;
            background: transparent !important;
            color: rgba(255, 255, 255, 0.55) !important;
            font-size: 13px !important;
            font-weight: 400 !important;
            line-height: 17px !important;
            font-family: inherit !important;
            cursor: pointer !important;
            user-select: none !important;
            box-sizing: border-box !important;
            text-align: left !important;
            outline: none !important;
            transition: color 0.16s ease !important;
        }
        #${PIN_SECTION_ID}.is-inside-list .gemini-pin-sec-header {
            padding: 0 8px !important;
        }
        .gemini-pin-sec-header:hover {
            color: rgba(255, 255, 255, 0.85) !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-header {
            color: rgba(0, 0, 0, 0.55) !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-header:hover {
            color: rgba(0, 0, 0, 0.85) !important;
        }
        .gemini-pin-sec-title {
            line-height: 17px !important;
            white-space: nowrap !important;
        }
        .gemini-pin-sec-badge {
            font-size: 11px !important;
            font-weight: 500 !important;
            line-height: 16px !important;
            padding: 0 6px !important;
            border-radius: 9999px !important;
            background: rgba(255, 255, 255, 0.06) !important;
            color: inherit !important;
            font-variant-numeric: tabular-nums !important;
            flex-shrink: 0 !important;
        }
        .gemini-pin-sec-badge:empty {
            display: none !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-badge {
            background: rgba(0, 0, 0, 0.06) !important;
        }
        .gemini-pin-sec-chevron {
            display: inline-flex !important;
            align-items: center !important;
            justify-content: center !important;
            width: 16px !important;
            height: 16px !important;
            flex-shrink: 0 !important;
            opacity: 0 !important;
            transform: rotate(0deg) !important;
            transition: transform 0.18s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.16s ease !important;
        }
        .gemini-pin-sec-header:hover .gemini-pin-sec-chevron,
        #${PIN_SECTION_ID}.is-collapsed .gemini-pin-sec-chevron {
            opacity: 0.85 !important;
        }
        #${PIN_SECTION_ID}.is-collapsed .gemini-pin-sec-chevron {
            transform: rotate(-90deg) !important;
        }
        .gemini-pin-sec-spinner {
            display: none !important;
            width: 12px !important;
            height: 12px !important;
            border: 1.5px solid rgba(168, 199, 250, 0.28) !important;
            border-top-color: var(--gem-sys-color--primary, #a8c7fa) !important;
            border-radius: 50% !important;
            animation: gemini-pin-spin 0.75s linear infinite !important;
            flex-shrink: 0 !important;
        }
        #${PIN_SECTION_ID}.is-probing .gemini-pin-sec-chevron {
            display: none !important;
        }
        #${PIN_SECTION_ID}.is-probing .gemini-pin-sec-spinner {
            display: inline-block !important;
        }
        .gemini-pin-sec-list {
            display: flex !important;
            flex-direction: column !important;
            padding: 0 8px !important;
            margin: 0 !important;
            box-sizing: border-box !important;
        }
        #${PIN_SECTION_ID}.is-inside-list .gemini-pin-sec-list {
            padding: 0 !important;
        }
        #${PIN_SECTION_ID}.is-collapsed .gemini-pin-sec-list,
        #${PIN_SECTION_ID}.is-probing .gemini-pin-sec-list {
            display: none !important;
        }
        .gemini-pin-sec-row {
            position: relative !important;
            display: flex !important;
            align-items: center !important;
            height: 32px !important;
            border-radius: 9999px !important;
            box-sizing: border-box !important;
            transition: background 0.14s ease !important;
        }
        .gemini-pin-sec-row:hover,
        .gemini-pin-sec-row.is-menu-open {
            background: rgba(255, 255, 255, 0.06) !important;
        }
        .gemini-pin-sec-row.is-active {
            background: rgba(255, 255, 255, 0.09) !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-row:hover,
        body:not(.dark-theme) .gemini-pin-sec-row.is-menu-open {
            background: rgba(0, 0, 0, 0.05) !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-row.is-active {
            background: rgba(26, 115, 232, 0.12) !important;
        }
        .gemini-pin-sec-link {
            flex: 1 1 auto !important;
            min-width: 0 !important;
            display: flex !important;
            align-items: center !important;
            height: 100% !important;
            padding: 0 8px !important;
            text-decoration: none !important;
            color: var(--gem-sys-color--on-surface, #e6e6e6) !important;
            font-size: 13px !important;
            font-weight: 500 !important;
            line-height: 17px !important;
            box-sizing: border-box !important;
            outline: none !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-link {
            color: #1f1f1f !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-row.is-active .gemini-pin-sec-link {
            color: #1a73e8 !important;
        }
        .gemini-pin-sec-item-text {
            display: block !important;
            width: 100% !important;
            overflow: hidden !important;
            text-overflow: ellipsis !important;
            white-space: nowrap !important;
        }
        .gemini-pin-sec-more {
            flex: 0 0 auto !important;
            display: inline-flex !important;
            align-items: center !important;
            justify-content: center !important;
            width: 24px !important;
            height: 24px !important;
            margin-right: 4px !important;
            padding: 0 !important;
            border: none !important;
            border-radius: 50% !important;
            background: transparent !important;
            color: var(--gem-sys-color--on-surface-variant, #9aa0a6) !important;
            cursor: pointer !important;
            opacity: 0 !important;
            pointer-events: none !important;
            transition: opacity 0.14s ease, background 0.14s ease, color 0.14s ease !important;
        }
        .gemini-pin-sec-row:hover .gemini-pin-sec-more,
        .gemini-pin-sec-row:focus-within .gemini-pin-sec-more,
        .gemini-pin-sec-row.is-menu-open .gemini-pin-sec-more {
            opacity: 1 !important;
            pointer-events: auto !important;
        }
        .gemini-pin-sec-more:hover {
            background: rgba(255, 255, 255, 0.1) !important;
            color: var(--gem-sys-color--on-surface, #e6e6e6) !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-more {
            color: #5f6368 !important;
        }
        body:not(.dark-theme) .gemini-pin-sec-more:hover {
            background: rgba(0, 0, 0, 0.08) !important;
            color: #1f1f1f !important;
        }
        /* 原 All 分区标题视觉替换为 Recent / 最近（清空 gap 防止隐藏文本占 flex 间隙导致右偏） */
        body.gemini-pin-sections-mode:not(.gemini-probing) [data-gemini-recent-title="true"] {
            font-size: 0 !important;
            line-height: 0 !important;
            gap: 0 !important;
        }
        body.gemini-pin-sections-mode:not(.gemini-probing) [data-gemini-recent-title="true"]::after {
            content: attr(data-gemini-recent-label) !important;
            display: inline-block !important;
            font-size: 13px !important;
            line-height: 17px !important;
        }
        /* 无 chats-expandable-section 容器的新版 DOM 回退：在首条未置顶行上方渲染 Recent / 最近 */
        body.gemini-pin-sections-mode:not(.gemini-probing) [data-gemini-unpinned-first="true"] {
            position: relative !important;
            overflow: visible !important;
            margin-top: 38px !important;
        }
        body.gemini-pin-sections-mode:not(.gemini-probing) [data-gemini-unpinned-first="true"]::before {
            content: attr(data-gemini-recent-label) !important;
            position: absolute !important;
            left: 8px !important;
            right: 8px !important;
            top: -26px !important;
            height: 22px !important;
            line-height: 22px !important;
            font-size: 13px !important;
            font-weight: 400 !important;
            font-family: "Google Sans Flex", "Google Sans", "Helvetica Neue", "PingFang SC", "Microsoft YaHei", sans-serif !important;
            color: rgba(255, 255, 255, 0.55) !important;
            pointer-events: none !important;
            user-select: none !important;
            white-space: nowrap !important;
            overflow: hidden !important;
            text-overflow: ellipsis !important;
        }
        body:not(.dark-theme).gemini-pin-sections-mode:not(.gemini-probing) [data-gemini-unpinned-first="true"]::before {
            color: rgba(0, 0, 0, 0.55) !important;
        }
        html body.gemini-probing [data-gemini-pinned="true"] {
            display: block !important;
            visibility: hidden !important;
            pointer-events: none !important;
        }
    `;

    let isCollapsed = loadInitialPinCollapsed(activeConfig);
    let isSectionsCollapsed = false;
    let isProbing = false;
    let isProbeLocked = false;
    let probeAttempts = 0;
    let stagnantProbes = 0;
    let lastRenderedTotal = 0;
    let scheduleTimer = null;
    let probeTimer = null;
    let pinObserver = null;
    let bootInterval = null;
    let pinnedEntries = [];
    let pinPopoverApi = null;
    let pinToggleBtnEl = null;
    let pinSectionEl = null;
    let lastPinSectionSig = '';

    function isElementVisible(el) {
        return Boolean(el && (el.offsetParent !== null || el.getClientRects().length > 0));
    }

    function getConversationLinks() {
        const convList = document.querySelector('conversations-list');
        let candidates;
        let scoped = false;
        if (convList) {
            candidates = convList.querySelectorAll('a[href*="/app/"]');
            scoped = true;
        } else {
            const newRows = document.querySelectorAll(
                '[data-test-id="conversation"] a[href*="/app/"], [data-test-id="side-nav"] a[href*="/app/"]'
            );
            if (newRows.length) {
                candidates = newRows;
                scoped = true;
            } else {
                const sideScope = document.querySelector('side-navigation-content');
                const scope = sideScope || document;
                candidates = scope.querySelectorAll('a[href*="/app/"]');
                scoped = Boolean(sideScope);
            }
        }
        const result = [];
        for (const a of candidates) {
            const href = (a.getAttribute('href') || '').trim();
            // 排除账号头像等 continue 参数里带 /app/ 的外链
            if (!isConversationHref(href)) continue;
            // 已定位到侧栏作用域时跳过 getBoundingClientRect（避免逐条强制布局）
            if (!scoped && a.getBoundingClientRect().left > 350) continue;
            result.push(a);
        }
        return result;
    }

    let cachedSideScroller = null;

    function getScrollContainer(firstLink) {
        if (cachedSideScroller && cachedSideScroller.isConnected) return cachedSideScroller;
        const anyItem = firstLink || null;
        if (anyItem) {
            let el = anyItem.parentElement;
            while (el && el !== document.body) {
                const style = window.getComputedStyle(el);
                if ((style.overflowY === 'auto' || style.overflowY === 'scroll') && el.clientHeight > 0) {
                    cachedSideScroller = el;
                    return el;
                }
                el = el.parentElement;
            }
        }
        return document.querySelector('side-navigation-content infinite-scroller')
            || document.querySelector('[data-test-id="side-nav"] nav')
            || document.querySelector('[data-test-id="side-nav"]')
            || document.querySelector('mat-nav-list')
            || document.querySelector('side-nav');
    }

    function createSidebarSvg(paths, size = 14) {
        const ns = 'http://www.w3.org/2000/svg';
        const svg = document.createElementNS(ns, 'svg');
        svg.setAttribute('width', String(size));
        svg.setAttribute('height', String(size));
        svg.setAttribute('viewBox', '0 0 24 24');
        svg.setAttribute('fill', 'none');
        svg.setAttribute('stroke', 'currentColor');
        svg.setAttribute('stroke-width', '1.9');
        svg.setAttribute('stroke-linecap', 'round');
        svg.setAttribute('stroke-linejoin', 'round');
        for (const p of paths) {
            const node = document.createElementNS(ns, p.tag || 'path');
            for (const [k, v] of Object.entries(p)) {
                if (k !== 'tag') node.setAttribute(k, String(v));
            }
            svg.appendChild(node);
        }
        return svg;
    }

    function createPinGroupButton() {
        const btn = document.createElement('button');
        btn.id = PIN_TOGGLE_ID;
        btn.className = 'gemini-pin-group-btn is-empty';
        btn.type = 'button';

        const iconSpan = document.createElement('span');
        iconSpan.className = 'gemini-pin-icon';
        iconSpan.appendChild(createSidebarSvg([
            { tag: 'line', x1: 12, y1: 17, x2: 12, y2: 22 },
            { d: 'M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z' },
        ], 14));

        const textSpan = document.createElement('span');
        textSpan.className = 'gemini-pin-text';

        const badgeSpan = document.createElement('span');
        badgeSpan.className = 'gemini-pin-badge';

        const chevronSpan = document.createElement('span');
        chevronSpan.className = 'gemini-pin-chevron';
        chevronSpan.appendChild(createSidebarSvg([
            { tag: 'polyline', points: '6 9 12 15 18 9' },
        ], 14));

        const spinnerSpan = document.createElement('span');
        spinnerSpan.className = 'gemini-pin-spinner';

        btn.appendChild(iconSpan);
        btn.appendChild(textSpan);
        btn.appendChild(badgeSpan);
        btn.appendChild(chevronSpan);
        btn.appendChild(spinnerSpan);

        btn.addEventListener('mouseenter', () => {
            if (activeConfig.pinDisplayMode !== 'popover' || isProbing || !pinnedEntries.length) return;
            if (pinPopoverApi) pinPopoverApi.scheduleOpen(btn);
        });

        btn.addEventListener('mouseleave', () => {
            if (activeConfig.pinDisplayMode !== 'popover') return;
            if (pinPopoverApi) pinPopoverApi.scheduleClose();
        });

        btn.addEventListener('click', (e) => {
            e.stopPropagation();
            e.stopImmediatePropagation();
            e.preventDefault();
            if (activeConfig.pinDisplayMode === 'popover') {
                if (isProbing || !pinnedEntries.length) return;
                if (pinPopoverApi) pinPopoverApi.toggle(btn);
                return;
            }
            if (activeConfig.pinDisplayMode === 'sections') {
                isSectionsCollapsed = !isSectionsCollapsed;
            } else {
                isCollapsed = !isCollapsed;
                savePinCollapsed(isCollapsed);
            }
            probeAttempts = 0;
            stagnantProbes = 0;
            lastRenderedTotal = 0;
            schedulePinRun(50);
        });

        return btn;
    }

    function createPinSectionElement() {
        const section = document.createElement('div');
        section.id = PIN_SECTION_ID;
        section.className = 'is-empty';

        const headerBtn = document.createElement('button');
        headerBtn.className = 'gemini-pin-sec-header';
        headerBtn.type = 'button';

        const titleSpan = document.createElement('span');
        titleSpan.className = 'gemini-pin-sec-title';

        const badgeSpan = document.createElement('span');
        badgeSpan.className = 'gemini-pin-sec-badge';

        const chevronSpan = document.createElement('span');
        chevronSpan.className = 'gemini-pin-sec-chevron';
        chevronSpan.appendChild(createSidebarSvg([
            { tag: 'polyline', points: '6 9 12 15 18 9' },
        ], 14));

        const spinnerSpan = document.createElement('span');
        spinnerSpan.className = 'gemini-pin-sec-spinner';

        headerBtn.appendChild(titleSpan);
        headerBtn.appendChild(badgeSpan);
        headerBtn.appendChild(chevronSpan);
        headerBtn.appendChild(spinnerSpan);

        headerBtn.addEventListener('click', (e) => {
            e.preventDefault();
            e.stopPropagation();
            isSectionsCollapsed = !isSectionsCollapsed;
            renderPinSection(lastPinnedCount);
        });

        const listEl = document.createElement('div');
        listEl.className = 'gemini-pin-sec-list';
        listEl.setAttribute('role', 'list');

        section.appendChild(headerBtn);
        section.appendChild(listEl);
        return section;
    }

    function mountPinSection() {
        if (!activeConfig.pinCollapseEnabled || activeConfig.pinDisplayMode !== 'sections' || !document.body) {
            return null;
        }
        const chatsSection = document.querySelector('[data-test-id="chats-expandable-section"]');
        const convList = getConversationListRoot();
        const existing = pinSectionEl && pinSectionEl.isConnected
            ? pinSectionEl
            : document.getElementById(PIN_SECTION_ID);

        if (chatsSection && chatsSection.parentElement) {
            const sec = existing || createPinSectionElement();
            sec.classList.remove('is-inside-list');
            if (sec.nextElementSibling !== chatsSection) {
                chatsSection.insertAdjacentElement('beforebegin', sec);
            }
            pinSectionEl = sec;
            return { section: sec, chatsSection };
        }

        if (convList) {
            const sec = existing || createPinSectionElement();
            sec.classList.add('is-inside-list');
            if (sec.parentElement !== convList) {
                convList.insertAdjacentElement('afterbegin', sec);
            }
            pinSectionEl = sec;
            return { section: sec, chatsSection: null };
        }
        return null;
    }

    function clearPinSectionDOM() {
        const sec = pinSectionEl || document.getElementById(PIN_SECTION_ID);
        if (sec) sec.remove();
        pinSectionEl = null;
        lastPinSectionSig = '';
        document.querySelectorAll('[data-gemini-recent-title]').forEach((el) => {
            el.removeAttribute('data-gemini-recent-title');
            el.removeAttribute('data-gemini-recent-label');
        });
    }

    function renderPinSection(pinnedCount = lastPinnedCount) {
        if (activeConfig.pinDisplayMode !== 'sections') {
            clearPinSectionDOM();
            return;
        }
        const mounted = mountPinSection();
        if (!mounted || !mounted.section) return;
        const { section } = mounted;

        const isEmpty = !isProbing && pinnedCount === 0;
        section.classList.toggle('is-empty', isEmpty);
        section.classList.toggle('is-collapsed', isSectionsCollapsed);
        section.classList.toggle('is-probing', isProbing);

        const headerBtn = section.querySelector('.gemini-pin-sec-header');
        const titleSpan = section.querySelector('.gemini-pin-sec-title');
        const badgeSpan = section.querySelector('.gemini-pin-sec-badge');
        const listEl = section.querySelector('.gemini-pin-sec-list');
        if (!headerBtn || !listEl) return;

        const nextTitle = isProbing ? t('pinLoading') : t('pinSectionPinned');
        const nextBadge = isProbing ? '' : (pinnedCount > 0 ? String(pinnedCount) : '');
        const nextAria = isProbing
            ? t('pinLoadingTitle')
            : (isSectionsCollapsed ? t('pinShowTitle', { n: pinnedCount }) : t('pinHideTitle', { n: pinnedCount }));

        headerBtn.setAttribute('aria-expanded', String(!isSectionsCollapsed));
        if (headerBtn.getAttribute('aria-label') !== nextAria) headerBtn.setAttribute('aria-label', nextAria);
        if (titleSpan && titleSpan.textContent !== nextTitle) titleSpan.textContent = nextTitle;
        if (badgeSpan && badgeSpan.textContent !== nextBadge) badgeSpan.textContent = nextBadge;

        if (isEmpty || isProbing || isSectionsCollapsed) return;

        const activeMenuKey = (pinPopoverApi && typeof pinPopoverApi.getActiveMenuKey === 'function')
            ? (pinPopoverApi.getActiveMenuKey() || '')
            : '';
        const sig = `${detectPageLanguage()}|${activeMenuKey}|${pinnedEntries.map((item) => `${item.href}\t${item.title}\t${item.isActive ? 1 : 0}`).join('\n')}`;
        if (sig === lastPinSectionSig && listEl.children.length === pinnedEntries.length) return;
        lastPinSectionSig = sig;

        listEl.textContent = '';
        const frag = document.createDocumentFragment();
        const moreAria = t('pinMoreAria');
        for (const item of pinnedEntries) {
            const rowEl = document.createElement('div');
            rowEl.className = `gemini-pin-sec-row${item.isActive ? ' is-active' : ''}`;
            rowEl.setAttribute('role', 'listitem');

            const linkEl = document.createElement('a');
            linkEl.className = 'gemini-pin-sec-link';
            linkEl.href = item.href || '#';
            linkEl.title = item.title;
            if (item.isActive) linkEl.setAttribute('aria-current', 'page');

            const textEl = document.createElement('span');
            textEl.className = 'gemini-pin-sec-item-text';
            textEl.textContent = item.title;
            linkEl.appendChild(textEl);

            linkEl.addEventListener('click', (e) => {
                if (e.ctrlKey || e.metaKey || e.shiftKey || e.altKey || e.button !== 0) return;
                e.preventDefault();
                if (item.link && item.link.isConnected) {
                    item.link.click();
                } else if (item.href) {
                    window.location.href = item.href;
                }
            });
            rowEl.appendChild(linkEl);

            const hasMenu = Boolean(pinPopoverApi && typeof pinPopoverApi.hasNativeMenu === 'function' && pinPopoverApi.hasNativeMenu(item.row));
            if (hasMenu) {
                const moreBtn = document.createElement('button');
                moreBtn.className = 'gemini-pin-sec-more';
                moreBtn.type = 'button';
                moreBtn.setAttribute('aria-label', moreAria);
                moreBtn.title = moreAria;
                moreBtn.appendChild(createSidebarSvg([
                    { tag: 'circle', cx: 12, cy: 5, r: 1.5, fill: 'currentColor', stroke: 'none' },
                    { tag: 'circle', cx: 12, cy: 12, r: 1.5, fill: 'currentColor', stroke: 'none' },
                    { tag: 'circle', cx: 12, cy: 19, r: 1.5, fill: 'currentColor', stroke: 'none' },
                ], 14));
                moreBtn.addEventListener('click', (e) => {
                    e.preventDefault();
                    e.stopPropagation();
                    if (pinPopoverApi && typeof pinPopoverApi.openNativeMenu === 'function') {
                        pinPopoverApi.openNativeMenu(item, rowEl, moreBtn, e.detail !== 0);
                    }
                });
                rowEl.appendChild(moreBtn);
            }

            frag.appendChild(rowEl);
        }
        listEl.appendChild(frag);
    }

    let lastPinnedCount = 0;

    function refreshPinUI(pinnedCount = lastPinnedCount) {
        lastPinnedCount = pinnedCount;
        const btn = document.getElementById(PIN_TOGGLE_ID);
        if (!btn) return;

        const isPopoverMode = activeConfig.pinDisplayMode === 'popover';
        const isSectionsMode = activeConfig.pinDisplayMode === 'sections';
        const effectiveCollapsed = (isPopoverMode || isSectionsMode) ? true : isCollapsed;
        const popOpen = isPopoverMode && !!(pinPopoverApi && pinPopoverApi.isOpen());
        const isEmpty = !isProbing && pinnedCount === 0;

        btn.classList.toggle('is-empty', isEmpty);
        btn.classList.toggle('is-collapsed', effectiveCollapsed);
        btn.classList.toggle('is-probing', isProbing);
        btn.classList.toggle('is-popover-open', popOpen);
        btn.setAttribute('aria-expanded', String(isPopoverMode ? popOpen : !effectiveCollapsed));

        const textSpan = btn.querySelector('.gemini-pin-text');
        const badgeSpan = btn.querySelector('.gemini-pin-badge');

        const nextText = isProbing
            ? t('pinLoading')
            : (isSectionsMode ? t('pinSectionPinned') : t('pinGroupTitle'));
        const nextBadge = isProbing ? '' : (pinnedCount > 0 ? String(pinnedCount) : '');
        const nextAria = isProbing
            ? t('pinLoadingTitle')
            : (isPopoverMode
                ? t('pinPopoverTip', { n: pinnedCount })
                : (effectiveCollapsed ? t('pinShowTitle', { n: pinnedCount }) : t('pinHideTitle', { n: pinnedCount })));

        if (textSpan && textSpan.textContent !== nextText) textSpan.textContent = nextText;
        if (badgeSpan && badgeSpan.textContent !== nextBadge) badgeSpan.textContent = nextBadge;
        if (btn.getAttribute('aria-label') !== nextAria) btn.setAttribute('aria-label', nextAria);

        renderPinSection(pinnedCount);
    }

    const rowPinnedCache = new WeakMap();

    function isItemPinned(row) {
        if (row.getAttribute('data-pinned') === 'true' || row.getAttribute('aria-pinned') === 'true') {
            return true;
        }
        // 行级缓存：行结构（子节点数 + 文本长度）未变化时直接复用上次判定
        const cacheKey = `${row.childElementCount}:${(row.textContent || '').length}`;
        const cached = rowPinnedCache.get(row);
        if (cached && cached.key === cacheKey) return cached.pinned;
        const pinned = detectItemPinned(row);
        rowPinnedCache.set(row, { key: cacheKey, pinned });
        return pinned;
    }

    function detectItemPinned(row) {
        // 先跑最便宜的属性/图标检查，未命中再做文本标记扫描
        const icons = row.querySelectorAll('mat-icon, .mat-icon');
        for (const icon of icons) {
            const txt = (icon.textContent || '').trim().toLowerCase();
            const fontIcon = (icon.getAttribute('fonticon') || '').toLowerCase();
            const name = (icon.getAttribute('data-mat-icon-name') || '').toLowerCase();
            if (PIN_ICON_NAMES.has(txt) || PIN_ICON_NAMES.has(fontIcon) || PIN_ICON_NAMES.has(name)) {
                return true;
            }
        }

        // 新版侧边栏：图标不再是 mat-icon，改用 data-icon 或 svg use 引用
        const iconRefs = row.querySelectorAll('[data-icon], svg use');
        for (const el of iconRefs) {
            const dataIcon = (el.getAttribute('data-icon') || '').toLowerCase();
            const ref = (el.getAttribute('href') || el.getAttribute('xlink:href') || '').toLowerCase();
            if (/(?:^|[\s_-])(keep|push_pin)(?:$|[\s_-])/.test(dataIcon) || /#(?:keep|push_pin)\b/.test(ref)) {
                return true;
            }
        }

        const actionButtons = row.querySelectorAll('button[aria-label], [role="button"][aria-label]');
        for (const btn of actionButtons) {
            const aria = (btn.getAttribute('aria-label') || '').trim().toLowerCase();
            if (UNPIN_ARIA_LABELS.has(aria) || UNPIN_ARIA_RE.test(aria)) {
                return true;
            }
        }

        // 新版侧边栏的固定标记文案；仅匹配整段文本，避免误伤恰好含相同字样的会话标题
        const markers = row.querySelectorAll('span, svg, [aria-label], [title]');
        for (const el of markers) {
            if (el.tagName === 'A') continue;
            const label = (el.getAttribute('aria-label') || el.getAttribute('title') || (el.children.length ? '' : el.textContent) || '').trim();
            if (label && PINNED_LABEL_RE.test(label)) return true;
        }
        return false;
    }

    function teardownPinFeature() {
        if (scheduleTimer) {
            clearTimeout(scheduleTimer);
            scheduleTimer = null;
        }
        if (probeTimer) {
            clearTimeout(probeTimer);
            probeTimer = null;
        }
        isProbing = false;
        isProbeLocked = false;
        pinnedEntries = [];
        if (pinPopoverApi) pinPopoverApi.closeNow();
        if (document.body) {
            document.body.classList.remove('gemini-hide-pinned', 'gemini-probing', 'gemini-pin-popover-mode', 'gemini-pin-sections-mode');
        }
        const btn = pinToggleBtnEl || document.getElementById(PIN_TOGGLE_ID);
        if (btn) btn.remove();
        pinToggleBtnEl = null;
        clearPinSectionDOM();
        document.querySelectorAll('[data-gemini-pinned-last], [data-gemini-pinned-active], [data-gemini-menu-anchor], [data-gemini-unpinned-first]').forEach((el) => {
            el.removeAttribute('data-gemini-pinned-last');
            el.removeAttribute('data-gemini-pinned-active');
            el.removeAttribute('data-gemini-menu-anchor');
            el.removeAttribute('data-gemini-unpinned-first');
            el.removeAttribute('data-gemini-recent-label');
            el.style.removeProperty('left');
            el.style.removeProperty('top');
        });
    }

    function getConversationListRoot() {
        const direct = document.querySelector('conversations-list, [data-test-id="conversations-list"]');
        if (direct) return direct;
        const newNav = document.querySelector('[data-test-id="side-nav"] nav');
        if (newNav && newNav.querySelector('a[href*="/app/"]')) return newNav;
        const links = getConversationLinks();
        if (!links.length) return null;
        const need = Math.min(2, links.length);
        let el = links[0].parentElement;
        while (el && el !== document.body) {
            const count = el.querySelectorAll('a[href*="/app/"]').length;
            if (count >= need) return el;
            el = el.parentElement;
        }
        return links[0].parentElement;
    }

    function mountPinButton() {
        if (!activeConfig.pinCollapseEnabled || !document.body) return;
        const convList = getConversationListRoot();
        if (!convList) return;
        const existing = document.getElementById(PIN_TOGGLE_ID);
        if (existing) {
            pinToggleBtnEl = existing;
            if (existing.parentElement === convList) return;
            existing.remove();
        }
        pinToggleBtnEl = createPinGroupButton();
        convList.insertAdjacentElement('afterbegin', pinToggleBtnEl);
        // 置顶按钮挂载后绑定侧栏局部观察器，减少对全局观察器的依赖
        if (typeof attachSidebarObserver === 'function') attachSidebarObserver();
    }

    function isCurrentActiveChat(link) {
        if (link.getAttribute('aria-current') === 'page') return true;
        if (link.classList.contains('is-active') || link.classList.contains('mdc-list-item--activated')) {
            return true;
        }
        const href = link.getAttribute('href') || '';
        const path = window.location.pathname || '';
        let hrefPath = href;
        try {
            hrefPath = new URL(href, window.location.origin).pathname;
        } catch (_) { }
        return /^(?:\/u\/\d+)?\/app\/[^/]+/.test(path) && hrefPath === path;
    }

    function extractConversationTitle(link) {
        const row = link.closest('[data-test-id="conversation"]') || link;
        const titleEl = link.querySelector('.title-text, .conversation-title, .mdc-list-item__primary-text, [data-test-id="conversation-title"]')
            || row.querySelector('[data-test-id="conversation-title"]');
        const raw = (titleEl ? titleEl.textContent : link.textContent) || '';
        return raw.replace(/\s+/g, ' ').trim();
    }

    function processConversations() {
        if (!activeConfig.pinCollapseEnabled || !document.body) return;

        // 侧边栏收起不可见时跳过扫描
        const convList = getConversationListRoot();
        if (!isElementVisible(convList)) return;

        const isPopoverMode = activeConfig.pinDisplayMode === 'popover';
        const isSectionsMode = activeConfig.pinDisplayMode === 'sections';
        // 分区模式下原生置顶行同样在列表内隐藏（改由上方独立 #gemini-pinned-section 渲染），
        // 以便 Recent 仅显示未置顶会话且自动探针能补拉足量未置顶会话。
        const effectiveCollapsed = (isPopoverMode || isSectionsMode) ? true : isCollapsed;
        const links = getConversationLinks();
        let pinnedCount = 0;
        let totalCount = 0;
        let unpinnedNonCurrentCount = 0;
        let lastPinnedRow = null;
        let firstUnpinnedRow = null;
        const seenRows = [];
        const nextPinnedEntries = [];

        for (const link of links) {
            const convWrap = link.closest('[data-test-id="conversation"]');
            const row = link.closest('mat-list-item')
                || link.closest('[role="listitem"]')
                || link.closest('.conversation-items-container')
                || (convWrap && convWrap !== link ? convWrap : null)
                || link.parentElement;
            if (!row) continue;
            seenRows.push(row);

            totalCount++;
            const active = isCurrentActiveChat(link);
            if (isItemPinned(row)) {
                if (row.getAttribute('data-gemini-pinned') !== 'true') {
                    row.setAttribute('data-gemini-pinned', 'true');
                }
                if (active) {
                    if (row.getAttribute('data-gemini-pinned-active') !== 'true') {
                        row.setAttribute('data-gemini-pinned-active', 'true');
                    }
                } else if (row.hasAttribute('data-gemini-pinned-active')) {
                    row.removeAttribute('data-gemini-pinned-active');
                }
                lastPinnedRow = row;
                pinnedCount++;
                nextPinnedEntries.push({
                    row,
                    link,
                    href: (link.getAttribute('href') || '').trim(),
                    title: extractConversationTitle(link) || 'Untitled',
                    isActive: active,
                });
            } else {
                if (row.hasAttribute('data-gemini-pinned')) {
                    row.removeAttribute('data-gemini-pinned');
                }
                if (row.hasAttribute('data-gemini-pinned-active')) {
                    row.removeAttribute('data-gemini-pinned-active');
                }
                if (!firstUnpinnedRow) {
                    firstUnpinnedRow = row;
                }
                if (!active) {
                    unpinnedNonCurrentCount++;
                }
            }
        }

        pinnedEntries = nextPinnedEntries;

        const chatsSection = isSectionsMode
            ? document.querySelector('[data-test-id="chats-expandable-section"]')
            : null;
        const recentTitleEl = chatsSection ? chatsSection.querySelector('.expandable-section-title') : null;
        const hasNativeSectionHeader = Boolean(recentTitleEl);
        const showSectionsHeaders = isSectionsMode && pinnedCount > 0;
        const recentLabel = showSectionsHeaders ? t('pinSectionRecent') : '';

        if (showSectionsHeaders && recentTitleEl) {
            if (recentTitleEl.getAttribute('data-gemini-recent-title') !== 'true') {
                recentTitleEl.setAttribute('data-gemini-recent-title', 'true');
            }
            if (recentTitleEl.getAttribute('data-gemini-recent-label') !== recentLabel) {
                recentTitleEl.setAttribute('data-gemini-recent-label', recentLabel);
            }
        } else {
            document.querySelectorAll('[data-gemini-recent-title]').forEach((el) => {
                el.removeAttribute('data-gemini-recent-title');
                el.removeAttribute('data-gemini-recent-label');
            });
        }

        const showFallbackRecentHeader = showSectionsHeaders && !hasNativeSectionHeader;
        for (const row of seenRows) {
            const isLast = row === lastPinnedRow;
            if (isLast && row.getAttribute('data-gemini-pinned-last') !== 'true') {
                row.setAttribute('data-gemini-pinned-last', 'true');
            } else if (!isLast && row.hasAttribute('data-gemini-pinned-last')) {
                row.removeAttribute('data-gemini-pinned-last');
            }

            const isFirstUnpinned = showFallbackRecentHeader && row === firstUnpinnedRow;
            if (isFirstUnpinned) {
                if (row.getAttribute('data-gemini-unpinned-first') !== 'true') {
                    row.setAttribute('data-gemini-unpinned-first', 'true');
                }
                if (row.getAttribute('data-gemini-recent-label') !== recentLabel) {
                    row.setAttribute('data-gemini-recent-label', recentLabel);
                }
            } else if (row.hasAttribute('data-gemini-unpinned-first')) {
                row.removeAttribute('data-gemini-unpinned-first');
                row.removeAttribute('data-gemini-recent-label');
            }
        }

        const maxAttempts = activeConfig.maxProbeAttempts;
        const cooldown = activeConfig.probeCooldownMs;
        const container = getScrollContainer(links[0]);
        const estimatedSlots = container ? Math.ceil(container.clientHeight / 34) : 18;
        const minUnpinnedToFill = Math.max(15, Math.min(24, estimatedSlots));

        // 刷新未置顶会话页时首屏会额外带出当前会话，需排除它再判断；
        // 且未置顶项不足一屏时隐藏置顶会没有滚动条，所以补拉到足够撑满侧栏为止。
        const needProbe = effectiveCollapsed
            && pinnedCount > 0
            && unpinnedNonCurrentCount < minUnpinnedToFill
            && probeAttempts < maxAttempts
            && stagnantProbes < 3;

        if (needProbe) {
            isProbing = true;
            document.body.classList.remove('gemini-hide-pinned', 'gemini-pin-popover-mode', 'gemini-pin-sections-mode');
            document.body.classList.add('gemini-probing');
            refreshPinUI(pinnedCount);

            if (!isProbeLocked) {
                isProbeLocked = true;
                const prevTotal = totalCount;
                if (container) {
                    container.scrollTop = container.scrollHeight;
                    container.dispatchEvent(new Event('scroll', { bubbles: true }));
                }

                probeTimer = setTimeout(() => {
                    probeTimer = null;
                    isProbeLocked = false;
                    probeAttempts++;
                    const currentLinks = getConversationLinks().length;
                    if (currentLinks <= prevTotal && currentLinks <= lastRenderedTotal) {
                        stagnantProbes++;
                    } else {
                        stagnantProbes = 0;
                        lastRenderedTotal = currentLinks;
                    }
                    schedulePinRun(50);
                }, cooldown);
            }
            return;
        }

        if (isProbing) {
            isProbing = false;
            isProbeLocked = false;
            if (probeTimer) {
                clearTimeout(probeTimer);
                probeTimer = null;
            }
            document.body.classList.remove('gemini-probing');
            if (container) {
                container.scrollTop = 0;
            }
        }

        document.body.classList.toggle('gemini-hide-pinned', effectiveCollapsed);
        document.body.classList.toggle('gemini-pin-popover-mode', isPopoverMode);
        document.body.classList.toggle('gemini-pin-sections-mode', isSectionsMode);
        refreshPinUI(pinnedCount);
        if (pinPopoverApi) {
            if (!isPopoverMode || pinnedCount === 0) {
                pinPopoverApi.closeNow();
            } else {
                pinPopoverApi.refreshIfOpen();
            }
        }
    }

    function schedulePinRun(delay = 120) {
        if (!activeConfig.pinCollapseEnabled) return;
        if (scheduleTimer) return;
        scheduleTimer = setTimeout(() => {
            scheduleTimer = null;
            mountPinButton();
            processConversations();
        }, delay);
    }

    function applyPinConfig(cfg) {
        const pinStyleEl = getOrCreateStyle(PIN_STYLE_ID);
        const nextCss = cfg.pinCollapseEnabled ? PIN_CSS : '';
        if (pinStyleEl.textContent !== nextCss) {
            pinStyleEl.textContent = nextCss;
        }
        if (cfg.pinCollapseEnabled) {
            schedulePinRun(30);
        } else {
            teardownPinFeature();
        }
    }

    // 新对话默认模型与推理强度
    const SILENT_MENU_STYLE_ID = 'gemini-enhancer-silent-menu-style';
    const SILENT_MENU_CSS = `
        body.gem-enh-silent-menu .cdk-overlay-container,
        body.gem-enh-silent-menu .cdk-overlay-popover {
            opacity: 0 !important;
            pointer-events: none !important;
        }
    `;

    let newChatSessionId = 0;
    let handledModelSessionId = -1;
    let userManualOverrideSessionId = -1;
    let isAutoSwitchingModel = false;
    let modelCheckTimer = null;
    let newChatClickTimer = null;
    let lastKnownPathname = window.location.pathname || '';
    let historyPatched = false;
    let origPushState = null;
    let origReplaceState = null;
    let popstateHandler = null;
    let docPointerHandler = null;
    let docClickHandler = null;

    function isNewChatUrl(pathname = window.location.pathname) {
        return NEW_CHAT_PATH_RE.test(pathname || '');
    }

    function sleep(ms) {
        return new Promise((resolve) => setTimeout(resolve, ms));
    }

    function extractModelKeyword(rawTarget) {
        const s = (rawTarget || '').trim();
        const stripped = s.replace(LEADING_VER_RE, '').trim();
        return {
            full: s.toLowerCase(),
            core: (stripped || s).toLowerCase(),
        };
    }

    function getPickerButton() {
        return document.querySelector('[data-test-id="bard-mode-menu-button"]');
    }

    function getPickerStatusText(btn) {
        if (!btn) return '';
        const aria = (btn.getAttribute('aria-label') || '').trim();
        const text = (btn.textContent || '').trim().replace(/\s+/g, ' ');
        return `${aria} ${text}`.toLowerCase();
    }

    function isModelMatchedOnButton(btn, targetName) {
        const { full, core } = extractModelKeyword(targetName);
        if (!full) return true;
        const status = getPickerStatusText(btn);
        return status.includes(full) || (core.length >= 2 && status.includes(core));
    }

    function isThinkingMatchedOnButton(btn, level, targetModelName) {
        if (!level) return true;
        if (extractModelKeyword(targetModelName).core === 'auto') return true;
        const aria = (btn.getAttribute('aria-label') || '').trim();
        const text = (btn.textContent || '').trim();
        const cap = targetModelName ? findModelCapability(targetModelName) : null;
        if (cap && !cap.supportsThinking) return true;
        const re = THINK_BTN_RE[level];
        if (re) {
            return re.test(aria) || re.test(text) || text.toLowerCase().endsWith(level.toLowerCase());
        }
        const lvLower = level.toLowerCase();
        return aria.toLowerCase().includes(lvLower) || text.toLowerCase().endsWith(lvLower);
    }

    function isModelOptionLocked(item) {
        if (!item) return true;
        if (item.disabled || item.getAttribute('aria-disabled') === 'true') return true;
        if ((item.getAttribute('data-test-id') || '').toLowerCase().includes('upsell')) return true;
        const icons = item.querySelectorAll('mat-icon, .mat-icon, span, svg, [data-icon]');
        for (const icon of icons) {
            const fi = (icon.getAttribute('fonticon') || '').toLowerCase();
            const nm = (icon.getAttribute('data-mat-icon-name') || '').toLowerCase();
            const tx = (icon.textContent || '').trim().toLowerCase();
            const di = (icon.getAttribute('data-icon') || '').toLowerCase();
            if (fi === 'lock' || nm === 'lock' || tx === 'lock' || di === 'lock') return true;
        }
        return false;
    }

    function getModeMenuOptionItems() {
        return Array.from(document.querySelectorAll(
            '[data-test-id^="bard-mode-option-"], gem-menu-item[data-test-id^="bard-mode-option-"]'
        ));
    }

    function findThinkingTriggerItem() {
        const items = document.querySelectorAll(
            '[role="menu"] [role="menuitem"], [role="menuitem"], gem-menu-item[role="menuitem"], .cdk-overlay-pane button, .cdk-overlay-pane [role="menuitem"]'
        );
        for (const el of items) {
            if ((el.getAttribute('data-test-id') || '').startsWith('bard-mode-option-')) continue;
            if (THINK_TRIGGER_RE.test((el.textContent || '').trim())) {
                return el;
            }
        }
        return null;
    }

    function findThinkingLevelOption(level) {
        if (!level) return null;
        const re = THINK_OPT_RE[level];
        const lvLower = level.toLowerCase();
        const items = document.querySelectorAll('[role="menuitemradio"], gem-menu-item[role="menuitemradio"]');
        for (const el of items) {
            if ((el.getAttribute('data-test-id') || '').startsWith('bard-mode-option-')) continue;
            const txt = (el.textContent || '').trim();
            if (re) {
                if (re.test(txt)) return el;
            } else {
                const firstLine = (txt.split('\n')[0] || '').trim().toLowerCase();
                if (firstLine === lvLower || txt.toLowerCase().startsWith(lvLower)) return el;
            }
        }
        return null;
    }

    async function waitForCondition(predicate, timeoutMs = 900, intervalMs = 45) {
        const start = Date.now();
        while (Date.now() - start < timeoutMs) {
            const res = predicate();
            if (res) return res;
            await sleep(intervalMs);
        }
        return predicate();
    }

    async function hideCdkPopover() {
        const popover = document.querySelector('.cdk-overlay-popover');
        if (popover && typeof popover.hidePopover === 'function') {
            try { popover.hidePopover(); } catch (_) { }
            await sleep(60);
        }
    }

    async function closeModeMenuSilently() {
        if (getModeMenuOptionItems().length === 0) return;
        const pickerBtn = getPickerButton();
        if (pickerBtn && pickerBtn.getAttribute('aria-expanded') === 'true') {
            pickerBtn.click();
            await waitForCondition(() => getModeMenuOptionItems().length === 0, 350);
        }
        if (getModeMenuOptionItems().length > 0) {
            await hideCdkPopover();
        }
        if (getModeMenuOptionItems().length > 0) {
            document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }));
            await sleep(60);
        }
    }

    async function readAvailableModelsFromPage() {
        const pickerBtn = getPickerButton();
        if (!pickerBtn) return [];
        const prevAuto = isAutoSwitchingModel;
        isAutoSwitchingModel = true;
        document.body.classList.add('gem-enh-silent-menu');
        try {
            if (getModeMenuOptionItems().length === 0) {
                pickerBtn.click();
                await waitForCondition(() => getModeMenuOptionItems().length > 0, 900);
            }
            const opts = getModeMenuOptionItems();
            const listMap = new Map();
            for (const el of opts) {
                const rawLines = (el.innerText || el.textContent || '')
                    .split('\n')
                    .map((s) => s.trim())
                    .filter(Boolean);
                const fullText = rawLines.join(' ').trim();
                const firstLine = rawLines[0] || '';
                const display = /^(auto|自动)$/i.test(firstLine)
                    ? firstLine
                    : (rawLines.length >= 2 ? rawLines[rawLines.length - 1] : (firstLine || fullText));
                const { core } = extractModelKeyword(display);
                const keyword = core === 'auto' ? 'Auto' : (display.replace(LEADING_VER_RE, '').trim() || display);
                const dedupeKey = (core || keyword).toLowerCase();
                const locked = isModelOptionLocked(el);
                const existing = listMap.get(dedupeKey);
                if (!existing || (existing.locked && !locked)) {
                    listMap.set(dedupeKey, { label: display, keyword, locked });
                }
            }
            const list = Array.from(listMap.values());
            await closeModeMenuSilently();
            return list;
        } finally {
            document.body.classList.remove('gem-enh-silent-menu');
            isAutoSwitchingModel = prevAuto;
        }
    }

    async function applyDefaultModelForNewChat(sessionId, retryCount = 0) {
        if (!activeConfig.modelLockEnabled) return;
        if (!activeConfig.targetModelName && !activeConfig.targetThinkingLevel) return;
        if (!isNewChatUrl()) return;
        if (sessionId !== newChatSessionId) return;
        if (userManualOverrideSessionId === sessionId) return;
        if (handledModelSessionId === sessionId) return;

        const pickerBtn = getPickerButton();
        if (!pickerBtn) {
            if (retryCount < 14) {
                modelCheckTimer = setTimeout(() => {
                    modelCheckTimer = null;
                    applyDefaultModelForNewChat(sessionId, retryCount + 1);
                }, 320);
            }
            return;
        }

        const targetModel = activeConfig.targetModelName;
        const targetLevel = activeConfig.targetThinkingLevel;

        if (
            isModelMatchedOnButton(pickerBtn, targetModel) &&
            isThinkingMatchedOnButton(pickerBtn, targetLevel, targetModel)
        ) {
            handledModelSessionId = sessionId;
            return;
        }

        if (isAutoSwitchingModel) return;

        isAutoSwitchingModel = true;
        document.body.classList.add('gem-enh-silent-menu');

        try {
            if (targetModel && !isModelMatchedOnButton(pickerBtn, targetModel)) {
                pickerBtn.click();
                const hasMenu = await waitForCondition(() => getModeMenuOptionItems().length > 0, 900);
                if (!hasMenu) {
                    handledModelSessionId = sessionId;
                    return;
                }

                const { full, core } = extractModelKeyword(targetModel);
                const matchedOpt = getModeMenuOptionItems().find((el) => {
                    const txt = (el.textContent || '').trim().replace(/\s+/g, ' ').toLowerCase();
                    return txt.includes(full) || (core.length >= 2 && txt.includes(core));
                });

                // 目标模型不存在或带锁时静默保留默认，不再重试
                if (!matchedOpt || isModelOptionLocked(matchedOpt)) {
                    await closeModeMenuSilently();
                    handledModelSessionId = sessionId;
                    return;
                }

                if (matchedOpt.getAttribute('aria-checked') !== 'true') {
                    matchedOpt.click();
                    await sleep(240);
                }
            }

            if (!isNewChatUrl() || sessionId !== newChatSessionId || userManualOverrideSessionId === sessionId) {
                await closeModeMenuSilently();
                return;
            }

            const latestBtn = getPickerButton();
            const targetCap = targetModel ? findModelCapability(targetModel) : null;
            const shouldAdjustThinking = !targetCap || targetCap.supportsThinking;
            if (
                latestBtn &&
                targetLevel &&
                shouldAdjustThinking &&
                !isThinkingMatchedOnButton(latestBtn, targetLevel, targetModel)
            ) {
                if (getModeMenuOptionItems().length === 0) {
                    latestBtn.click();
                    await waitForCondition(() => getModeMenuOptionItems().length > 0, 900);
                }

                const thinkTrigger = findThinkingTriggerItem();
                if (thinkTrigger && !thinkTrigger.disabled && thinkTrigger.getAttribute('aria-disabled') !== 'true') {
                    thinkTrigger.dispatchEvent(new MouseEvent('mouseenter', { bubbles: true }));
                    thinkTrigger.click();
                    await waitForCondition(() => !!findThinkingLevelOption(targetLevel), 650);

                    const levelOpt = findThinkingLevelOption(targetLevel);
                    if (levelOpt && !levelOpt.disabled && levelOpt.getAttribute('aria-disabled') !== 'true') {
                        if (levelOpt.getAttribute('aria-checked') !== 'true') {
                            levelOpt.click();
                            await sleep(180);
                        }
                    }
                }
            }

            await closeModeMenuSilently();
            handledModelSessionId = sessionId;
        } finally {
            document.body.classList.remove('gem-enh-silent-menu');
            isAutoSwitchingModel = false;
        }
    }

    function cancelPendingModelCheck() {
        if (modelCheckTimer) {
            clearTimeout(modelCheckTimer);
            modelCheckTimer = null;
        }
    }

    function triggerNewChatModelAlignment(delay = 260) {
        if (!activeConfig.modelLockEnabled) return;
        if (!isNewChatUrl()) return;
        cancelPendingModelCheck();
        newChatSessionId++;
        const sid = newChatSessionId;
        modelCheckTimer = setTimeout(() => {
            modelCheckTimer = null;
            applyDefaultModelForNewChat(sid, 0);
        }, delay);
    }

    function handleRouteChange(forceNewChat = false) {
        const curr = window.location.pathname || '';
        const changed = curr !== lastKnownPathname;
        if (!changed && !forceNewChat) return;
        lastKnownPathname = curr;

        if (isNewChatUrl(curr)) {
            triggerNewChatModelAlignment(300);
        } else {
            // 已有会话保留其原有模型
            cancelPendingModelCheck();
        }
        if (typeof resetNavScrollState === 'function') {
            resetNavScrollState();
        }
        if (typeof scheduleTurnNavSync === 'function') {
            scheduleTurnNavSync(150);
        }
        if (usageWidgetApi) {
            usageWidgetApi.syncMount();
        }
        if (activeConfig.pinCollapseEnabled) {
            schedulePinRun(80);
        }
        scheduleWidthAnchorSync(160);
    }

    function installModelListeners() {
        const silentStyle = getOrCreateStyle(SILENT_MENU_STYLE_ID);
        silentStyle.textContent = SILENT_MENU_CSS;

        if (!historyPatched) {
            historyPatched = true;
            origPushState = history.pushState;
            origReplaceState = history.replaceState;
            history.pushState = function (...args) {
                const ret = origPushState.apply(this, args);
                handleRouteChange(false);
                return ret;
            };
            history.replaceState = function (...args) {
                const ret = origReplaceState.apply(this, args);
                handleRouteChange(false);
                return ret;
            };
        }

        popstateHandler = () => handleRouteChange(false);
        window.addEventListener('popstate', popstateHandler);

        // 用户手动点模型切换或官方设置时，本次不再自动覆盖
        docPointerHandler = (e) => {
            const target = e.target;
            if (!target || typeof target.closest !== 'function') return;
            if (!isAutoSwitchingModel && target.closest('[data-test-id="bard-mode-menu-button"]')) {
                userManualOverrideSessionId = newChatSessionId;
                cancelPendingModelCheck();
            }
            if (!isAutoSwitchingTheme) {
                const btn = target.closest('button');
                if (btn && isOfficialSettingsButton(btn)) {
                    userManualThemeOverride = true;
                    cancelPendingThemeCheck();
                }
            }
        };
        document.addEventListener('pointerdown', docPointerHandler, true);

        docClickHandler = (e) => {
            const target = e.target;
            if (!target || typeof target.closest !== 'function') return;
            // 快速剪枝：非可交互元素直接放行
            const actionable = target.closest('a, button, [data-test-id="new-chat-button"]');
            if (!actionable) return;
            if (actionable.matches(NEW_CHAT_BTN_SELECTOR) || actionable.closest(NEW_CHAT_BTN_SELECTOR)) {
                if (newChatClickTimer) clearTimeout(newChatClickTimer);
                newChatClickTimer = setTimeout(() => {
                    newChatClickTimer = null;
                    handleRouteChange(true);
                }, 120);
            }
        };
        document.addEventListener('click', docClickHandler, true);

        lastKnownPathname = window.location.pathname || '';
        if (isNewChatUrl(lastKnownPathname)) {
            triggerNewChatModelAlignment(380);
        }
    }

    function teardownModelListeners() {
        cancelPendingModelCheck();
        if (newChatClickTimer) {
            clearTimeout(newChatClickTimer);
            newChatClickTimer = null;
        }
        if (historyPatched) {
            if (origPushState) history.pushState = origPushState;
            if (origReplaceState) history.replaceState = origReplaceState;
            historyPatched = false;
        }
        if (popstateHandler) {
            window.removeEventListener('popstate', popstateHandler);
            popstateHandler = null;
        }
        if (docPointerHandler) {
            document.removeEventListener('pointerdown', docPointerHandler, true);
            docPointerHandler = null;
        }
        if (docClickHandler) {
            document.removeEventListener('click', docClickHandler, true);
            docClickHandler = null;
        }
        if (document.body) {
            document.body.classList.remove('gem-enh-silent-menu');
        }
        const st = document.getElementById(SILENT_MENU_STYLE_ID);
        if (st) st.remove();
    }

    // 页面默认主题
    let isAutoSwitchingTheme = false;
    let userManualThemeOverride = false;
    let themeCheckTimer = null;

    function cancelPendingThemeCheck() {
        if (themeCheckTimer) {
            clearTimeout(themeCheckTimer);
            themeCheckTimer = null;
        }
    }

    function getCurrentGeminiThemeMode() {
        try {
            const v = localStorage.getItem(THEME_LS_KEY);
            if (v === 'Bard-Dark-Theme') return 'dark';
            if (v === 'Bard-Light-Theme') return 'light';
            if (v === 'Bard-System-Theme') return 'system';
        } catch (_) { }
        return 'system';
    }

    function isThemeSyncedInDOM(mode) {
        const expectedLs = THEME_LS_MAP[mode];
        if (!expectedLs) return true;
        try {
            if (localStorage.getItem(THEME_LS_KEY) !== expectedLs) return false;
        } catch (_) {
            return false;
        }
        if (!document.body) return false;
        const expectDark = mode === 'dark'
            || (mode === 'system' && window.matchMedia && window.matchMedia('(prefers-color-scheme: dark)').matches);
        return expectDark
            ? document.body.classList.contains('dark-theme')
            : document.body.classList.contains('light-theme') || !document.body.classList.contains('dark-theme');
    }

    function isOfficialSettingsButton(btn) {
        if (!btn || !btn.closest('side-navigation-content, bard-sidenav')) return false;
        const icons = btn.querySelectorAll('mat-icon, .mat-icon');
        let hasSettingsIcon = false;
        for (const icon of icons) {
            const s = `${icon.getAttribute('fonticon') || ''} ${icon.getAttribute('data-mat-icon-name') || ''} ${icon.textContent || ''}`.toLowerCase();
            if (/\bsettings\b/.test(s)) {
                hasSettingsIcon = true;
                break;
            }
        }
        if (!hasSettingsIcon) return false;
        const aria = (btn.getAttribute('aria-label') || '').trim();
        return /^(settings|设置)$/i.test(aria) || btn.getBoundingClientRect().top > window.innerHeight - 140;
    }

    function findOfficialSettingsButton() {
        const direct = document.querySelector('[data-test-id="settings-and-help-button"]');
        if (direct) return direct;
        const side = document.querySelector('side-navigation-content, bard-sidenav');
        if (!side) return null;
        for (const btn of side.querySelectorAll('button')) {
            if (isOfficialSettingsButton(btn)) return btn;
        }
        return null;
    }

    function findThemeMenuTrigger() {
        const byId = document.querySelector('[data-test-id="desktop-theme-menu-button"]');
        if (byId) return byId;
        const items = document.querySelectorAll('gem-menu-item, button[role="menuitem"], [role="menuitem"]');
        for (const el of items) {
            if (/\btheme\b|主题|外观/i.test((el.textContent || '').trim())) return el;
        }
        return null;
    }

    function findThemeRadioOption(mode) {
        const re = THEME_OPT_RE[mode];
        if (!re) return null;

        const isVisible = (el) => {
            if (!el || !el.isConnected) return false;
            const r = el.getBoundingClientRect();
            return r.width > 0 && r.height > 0;
        };
        const labelOf = (el) => {
            const own = (el.innerText || el.textContent || '').trim().replace(/\s+/g, ' ');
            const aria = (el.getAttribute('aria-label') || '').trim();
            return own || aria;
        };
        const pick = (selector, maxLen = 24) => {
            const nodes = Array.from(document.querySelectorAll(selector));
            let best = null;
            for (const el of nodes) {
                if (!isVisible(el)) continue;
                const label = labelOf(el);
                if (!label || label.length > maxLen) continue;
                if (!re.test(label)) continue;
                // 取最内层候选，避免点到包含多个选项的菜单容器
                if (el.querySelector(selector)) continue;
                if (!best || label.length < labelOf(best).length) best = el;
            }
            return best;
        };

        return pick('[role="menuitemradio"]')
            || pick('[role="menuitem"]')
            || pick('[role="option"]')
            || pick('[data-test-id*="theme" i]')
            || pick('button')
            || pick('[role="button"]');
    }

    async function closeOfficialSettingsMenuSilently(settingsBtn) {
        const menuOpen = () => !!document.querySelector('[data-test-id="desktop-theme-menu-button"]')
            || !!document.querySelector('[data-test-id="settings-and-help-button"][aria-expanded="true"]');

        if (settingsBtn && settingsBtn.getAttribute('aria-expanded') === 'true' && menuOpen()) {
            settingsBtn.click();
            await sleep(100);
        }
        await hideCdkPopover();

        for (let i = 0; i < 3 && menuOpen(); i++) {
            document.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', code: 'Escape', bubbles: true }));
            await sleep(70);
        }
        if (menuOpen() && settingsBtn && settingsBtn.getAttribute('aria-expanded') === 'true') {
            settingsBtn.click();
            await sleep(100);
        }
    }

    async function applyGeminiThemeMode(mode, { forceFromUI = false, retryCount = 0 } = {}) {
        if (!THEME_LS_MAP[mode]) return;
        if (!forceFromUI && userManualThemeOverride) return;

        preApplyThemeStorage(mode);
        if (isThemeSyncedInDOM(mode)) return;

        if (isAutoSwitchingTheme) {
            if (retryCount < 6) {
                cancelPendingThemeCheck();
                themeCheckTimer = setTimeout(() => {
                    themeCheckTimer = null;
                    applyGeminiThemeMode(mode, { forceFromUI, retryCount: retryCount + 1 });
                }, 260);
            }
            return;
        }

        const settingsBtn = findOfficialSettingsButton();
        if (!settingsBtn) {
            if (!forceFromUI && retryCount < 14) {
                cancelPendingThemeCheck();
                themeCheckTimer = setTimeout(() => {
                    themeCheckTimer = null;
                    applyGeminiThemeMode(mode, { forceFromUI, retryCount: retryCount + 1 });
                }, 320);
            }
            return;
        }

        isAutoSwitchingTheme = true;
        document.body.classList.add('gem-enh-silent-menu');
        try {
            if (!findThemeMenuTrigger()) {
                settingsBtn.click();
                await waitForCondition(() => !!findThemeMenuTrigger(), 900);
            }
            const themeTrigger = findThemeMenuTrigger();
            if (themeTrigger) {
                themeTrigger.dispatchEvent(new MouseEvent('mouseenter', { bubbles: true }));
                themeTrigger.click();
                await waitForCondition(() => !!findThemeRadioOption(mode), 750);
                const radio = findThemeRadioOption(mode);
                if (radio && radio.getAttribute('aria-checked') !== 'true') {
                    radio.click();
                    await sleep(160);
                }
            }
            await closeOfficialSettingsMenuSilently(settingsBtn);
        } finally {
            document.body.classList.remove('gem-enh-silent-menu');
            isAutoSwitchingTheme = false;
        }
    }

    function scheduleInitialThemeSync() {
        if (activeConfig.themeMode === 'default') return;
        cancelPendingThemeCheck();
        themeCheckTimer = setTimeout(() => {
            themeCheckTimer = null;
            applyGeminiThemeMode(activeConfig.themeMode, { forceFromUI: false, retryCount: 0 });
        }, 300);
    }

    let updateTriggerGeometry = null;
    let scheduleTurnNavSync = null;
    let refreshTurnNavNow = null;
    let resetTurnNavPosition = null;
    let resetNavScrollState = null;
    let maybeRebindSideNav = null;
    let teardownTurnNav = null;
    let usageWidgetApi = null;

    function applyConfigToPage(cfg) {
        activeConfig = sanitizeConfig(cfg);
        applyWidthConfig(activeConfig);
        if (!activeConfig.longChatOptEnabled) {
            clearLongChatRenderOpt();
        }
        applyPinConfig(activeConfig);
        refreshPinUI(lastPinnedCount);
        if (typeof updateTriggerGeometry === 'function') {
            updateTriggerGeometry(activeConfig);
        }
        if (typeof refreshTurnNavNow === 'function') {
            refreshTurnNavNow();
        }
        if (typeof resetTurnNavPosition === 'function') {
            resetTurnNavPosition();
        }
        if (usageWidgetApi) {
            usageWidgetApi.onConfigChange();
        }
    }

    // Gemini 启用了 TrustedHTML，DOM 统一用原生 API 构建
    const SVG_NS = 'http://www.w3.org/2000/svg';

    function h(tag, attrs = {}, children = []) {
        const el = document.createElement(tag);
        for (const [k, v] of Object.entries(attrs)) {
            if (v === undefined || v === null) continue;
            if (k === 'class') {
                el.className = v;
            } else if (k === 'text') {
                el.textContent = String(v);
            } else if (k === 'style' && typeof v === 'object') {
                Object.assign(el.style, v);
            } else if (k === 'dataset' && typeof v === 'object') {
                Object.assign(el.dataset, v);
            } else if (k.startsWith('on') && typeof v === 'function') {
                el.addEventListener(k.slice(2).toLowerCase(), v);
            } else if (k in el && typeof v === 'boolean') {
                el[k] = v;
            } else {
                el.setAttribute(k, String(v));
            }
        }
        const list = Array.isArray(children) ? children : [children];
        for (const child of list) {
            if (child === null || child === undefined || child === false) continue;
            if (typeof child === 'string' || typeof child === 'number') {
                el.appendChild(document.createTextNode(String(child)));
            } else {
                el.appendChild(child);
            }
        }
        return el;
    }

    function svgIcon(paths, size = 18, viewBox = '0 0 24 24') {
        const svg = document.createElementNS(SVG_NS, 'svg');
        svg.setAttribute('width', String(size));
        svg.setAttribute('height', String(size));
        svg.setAttribute('viewBox', viewBox);
        svg.setAttribute('fill', 'none');
        svg.setAttribute('stroke', 'currentColor');
        svg.setAttribute('stroke-width', '2');
        svg.setAttribute('stroke-linecap', 'round');
        svg.setAttribute('stroke-linejoin', 'round');
        svg.setAttribute('aria-hidden', 'true');

        for (const def of paths) {
            const node = document.createElementNS(SVG_NS, def.tag || 'path');
            for (const [k, v] of Object.entries(def)) {
                if (k === 'tag') continue;
                node.setAttribute(k, String(v));
            }
            svg.appendChild(node);
        }
        return svg;
    }

    const ICONS = {
        gear: (size = 20) => svgIcon([
            { tag: 'circle', cx: 12, cy: 12, r: 3 },
            { d: 'M19.4 15a1.65 1.65 0 0 0 .33 1.82l.06.06a2 2 0 1 1-2.83 2.83l-.06-.06a1.65 1.65 0 0 0-1.82-.33 1.65 1.65 0 0 0-1 1.51V21a2 2 0 1 1-4 0v-.09A1.65 1.65 0 0 0 9 19.4a1.65 1.65 0 0 0-1.82.33l-.06.06a2 2 0 1 1-2.83-2.83l.06-.06a1.65 1.65 0 0 0 .33-1.82 1.65 1.65 0 0 0-1.51-1H3a2 2 0 1 1 0-4h.09A1.65 1.65 0 0 0 4.6 9a1.65 1.65 0 0 0-.33-1.82l-.06-.06a2 2 0 1 1 2.83-2.83l.06.06a1.65 1.65 0 0 0 1.82.33H9a1.65 1.65 0 0 0 1-1.51V3a2 2 0 1 1 4 0v.09a1.65 1.65 0 0 0 1 1.51 1.65 1.65 0 0 0 1.82-.33l.06-.06a2 2 0 1 1 2.83 2.83l-.06.06a1.65 1.65 0 0 0-.33 1.82V9a1.65 1.65 0 0 0 1.51 1H21a2 2 0 1 1 0 4h-.09a1.65 1.65 0 0 0-1.51 1z' },
        ], size),
        width: (size = 16) => svgIcon([
            { d: 'M8 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h3' },
            { d: 'M16 3h3a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2h-3' },
            { d: 'M12 7v10' },
            { d: 'M8 12h8' },
        ], size),
        compass: (size = 16) => svgIcon([
            { tag: 'circle', cx: 12, cy: 12, r: 9 },
            { tag: 'polygon', points: '16.24 7.76 14.12 14.12 7.76 16.24 9.88 9.88 16.24 7.76' },
        ], size),
        pin: (size = 16) => svgIcon([
            { d: 'M12 17v5' },
            { d: 'M9 10.76a2 2 0 0 1-1.11 1.79l-1.78.9A2 2 0 0 0 5 15.24V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.76a2 2 0 0 0-1.11-1.79l-1.78-.9A2 2 0 0 1 15 10.76V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z' },
        ], size),
        sparkles: (size = 16) => svgIcon([
            { d: 'M12 3l1.9 5.1L19 10l-5.1 1.9L12 17l-1.9-5.1L5 10l5.1-1.9L12 3z' },
            { d: 'M19 16l.8 2.2L22 19l-2.2.8L19 22l-.8-2.2L16 19l2.2-.8L19 16z' },
        ], size),
        sliders: (size = 16) => svgIcon([
            { tag: 'line', x1: 4, y1: 21, x2: 4, y2: 14 },
            { tag: 'line', x1: 4, y1: 10, x2: 4, y2: 3 },
            { tag: 'line', x1: 12, y1: 21, x2: 12, y2: 12 },
            { tag: 'line', x1: 12, y1: 8, x2: 12, y2: 3 },
            { tag: 'line', x1: 20, y1: 21, x2: 20, y2: 16 },
            { tag: 'line', x1: 20, y1: 12, x2: 20, y2: 3 },
            { tag: 'line', x1: 1, y1: 14, x2: 7, y2: 14 },
            { tag: 'line', x1: 9, y1: 8, x2: 15, y2: 8 },
            { tag: 'line', x1: 17, y1: 16, x2: 23, y2: 16 },
        ], size),
        backup: (size = 16) => svgIcon([
            { d: 'M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4' },
            { tag: 'polyline', points: '7 10 12 15 17 10' },
            { tag: 'line', x1: 12, y1: 15, x2: 12, y2: 3 },
        ], size),
        close: (size = 18) => svgIcon([
            { tag: 'line', x1: 18, y1: 6, x2: 6, y2: 18 },
            { tag: 'line', x1: 6, y1: 6, x2: 18, y2: 18 },
        ], size),
        chevronDown: (size = 14) => svgIcon([
            { tag: 'polyline', points: '6 9 12 15 18 9' },
        ], size),
        minus: (size = 12) => svgIcon([
            { tag: 'line', x1: 5, y1: 12, x2: 19, y2: 12 },
        ], size),
        plus: (size = 12) => svgIcon([
            { tag: 'line', x1: 12, y1: 5, x2: 12, y2: 19 },
            { tag: 'line', x1: 5, y1: 12, x2: 19, y2: 12 },
        ], size),
        search: (size = 13) => svgIcon([
            { tag: 'circle', cx: 11, cy: 11, r: 7 },
            { tag: 'line', x1: 20, y1: 20, x2: 16.65, y2: 16.65 },
        ], size),
        arrowUp: (size = 17) => svgIcon([
            { tag: 'line', x1: 12, y1: 19, x2: 12, y2: 5 },
            { tag: 'polyline', points: '5 12 12 5 19 12' },
        ], size),
        refresh: (size = 14) => svgIcon([
            { d: 'M21 12a9 9 0 1 1-2.64-6.36' },
            { tag: 'polyline', points: '21 3 21 9 15 9' },
        ], size),
        externalLink: (size = 13) => svgIcon([
            { d: 'M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6' },
            { tag: 'polyline', points: '15 3 21 3 21 9' },
            { tag: 'line', x1: 10, y1: 14, x2: 21, y2: 3 },
        ], size),
        moreVert: (size = 15) => svgIcon([
            { tag: 'circle', cx: 12, cy: 5, r: 1.4, fill: 'currentColor', stroke: 'none' },
            { tag: 'circle', cx: 12, cy: 12, r: 1.4, fill: 'currentColor', stroke: 'none' },
            { tag: 'circle', cx: 12, cy: 19, r: 1.4, fill: 'currentColor', stroke: 'none' },
        ], size),
    };

    // Shadow DOM 悬浮入口与设置面板
    const UI_HOST_ID = 'gemini-enhancer-ui-host';
    const USAGE_BTN_ID = 'gemini-enhancer-usage-btn';
    const USAGE_STYLE_ID = 'gemini-enhancer-usage-style';
    let uiHost = null;
    let openSettingsModal = null;
    let keydownHandler = null;
    let edgeMouseMoveHandler = null;
    let edgeMouseDownHandler = null;
    let edgeMouseLeaveHandler = null;
    let themeObserver = null;

    function isDarkTheme() {
        if (!document.body) return true;
        if (document.body.classList.contains('dark-theme')) return true;
        if (document.body.classList.contains('light-theme')) return false;
        const bg = window.getComputedStyle(document.body).backgroundColor || '';
        const m = bg.match(/\d+/g);
        if (!m || m.length < 3) return true;
        const lum = 0.299 * Number(m[0]) + 0.587 * Number(m[1]) + 0.114 * Number(m[2]);
        return lum < 128;
    }

    const SHADOW_CSS = `
        :host {
            all: initial;
            color-scheme: dark;
            font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", "PingFang SC", "Microsoft YaHei", Roboto, sans-serif;
            --ge-bg: #141517;
            --ge-bg-sidebar: #1a1b1e;
            --ge-bg-elevated: #222428;
            --ge-bg-hover: rgba(255, 255, 255, 0.07);
            --ge-bg-input: #101113;
            --ge-border: rgba(255, 255, 255, 0.11);
            --ge-border-strong: rgba(255, 255, 255, 0.2);
            --ge-text: #e8eaed;
            --ge-text-muted: #9aa0a6;
            --ge-accent: #8ab4f8;
            --ge-accent-bg: rgba(138, 180, 248, 0.16);
            --ge-accent-solid: #1a73e8;
            --ge-accent-solid-hover: #2b7de9;
            --ge-danger: #f28b82;
            --ge-danger-bg: rgba(242, 139, 130, 0.14);
            --ge-shadow: 0 20px 60px rgba(0, 0, 0, 0.62), 0 0 0 1px rgba(255, 255, 255, 0.08);
            --ge-fab-bg: #18191c;
            --ge-fab-hover: #24262b;
            --ge-fab-text: #e8eaed;
            --ge-scroll-thumb: rgba(255, 255, 255, 0.2);
            --ge-scroll-thumb-hover: rgba(255, 255, 255, 0.34);
            --ge-range-track: rgba(255, 255, 255, 0.14);
            --ge-rail-idle: rgba(255, 255, 255, 0.18);
            --ge-rail-idle-active: rgba(255, 255, 255, 0.62);
            --ge-rail-hover: rgba(255, 255, 255, 0.34);
            --ge-rail-pointer: rgba(255, 255, 255, 0.72);
            --ge-rail-active: #ffffff;
            --ge-rail-active-glow: rgba(255, 255, 255, 0.32);
        }

        :host([data-theme="light"]) {
            color-scheme: light;
            --ge-bg: #ffffff;
            --ge-bg-sidebar: #f6f8fa;
            --ge-bg-elevated: #eef1f5;
            --ge-bg-hover: rgba(0, 0, 0, 0.05);
            --ge-bg-input: #ffffff;
            --ge-border: rgba(0, 0, 0, 0.1);
            --ge-border-strong: rgba(0, 0, 0, 0.18);
            --ge-text: #1f1f1f;
            --ge-text-muted: #5f6368;
            --ge-accent: #1a73e8;
            --ge-accent-bg: rgba(26, 115, 232, 0.12);
            --ge-accent-solid: #1a73e8;
            --ge-accent-solid-hover: #1557b0;
            --ge-danger: #d93025;
            --ge-danger-bg: rgba(217, 48, 37, 0.1);
            --ge-shadow: 0 20px 56px rgba(0, 0, 0, 0.2), 0 0 0 1px rgba(0, 0, 0, 0.08);
            --ge-fab-bg: #ffffff;
            --ge-fab-hover: #f1f3f4;
            --ge-fab-text: #1f1f1f;
            --ge-scroll-thumb: rgba(0, 0, 0, 0.2);
            --ge-scroll-thumb-hover: rgba(0, 0, 0, 0.34);
            --ge-range-track: rgba(0, 0, 0, 0.13);
            --ge-rail-idle: rgba(0, 0, 0, 0.16);
            --ge-rail-idle-active: rgba(0, 0, 0, 0.56);
            --ge-rail-hover: rgba(0, 0, 0, 0.3);
            --ge-rail-pointer: rgba(0, 0, 0, 0.66);
            --ge-rail-active: #111318;
            --ge-rail-active-glow: rgba(0, 0, 0, 0.18);
        }

        * {
            box-sizing: border-box;
        }

        /* 右下角设置入口按钮 */
        .ge-fab-wrap {
            position: fixed;
            right: 20px;
            bottom: var(--ge-trigger-bottom, 24px);
            z-index: 52;
            transform: translateX(calc(100% + 28px));
            opacity: 0;
            pointer-events: none;
            transition: transform 0.24s cubic-bezier(0.22, 1, 0.36, 1), opacity 0.2s ease;
        }

        .ge-fab-wrap.is-visible {
            transform: translateX(0);
            opacity: 1;
            pointer-events: auto;
        }

        .ge-fab-btn {
            width: 42px;
            height: 42px;
            border-radius: 12px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-fab-bg);
            color: var(--ge-fab-text);
            display: flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            box-shadow: 0 6px 20px rgba(0, 0, 0, 0.38);
            transition: background 0.16s ease, transform 0.16s ease, border-color 0.16s ease;
            padding: 0;
            outline: none;
        }

        .ge-fab-btn:hover {
            background: var(--ge-fab-hover);
            border-color: var(--ge-accent);
            transform: scale(1.05);
        }

        .ge-fab-btn:hover svg {
            transform: rotate(35deg);
        }

        .ge-fab-btn svg {
            transition: transform 0.28s ease;
        }

        /* 右下角回到顶部按钮（位于设置按钮上方，避开滚动条） */
        .ge-btt-btn {
            position: fixed;
            right: 21px;
            bottom: calc(var(--ge-trigger-bottom, 24px) + 52px);
            z-index: 52;
            width: 40px;
            height: 40px;
            border-radius: 9999px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-fab-bg);
            color: var(--ge-text-muted);
            box-shadow: 0 6px 20px rgba(0, 0, 0, 0.32);
            display: flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            padding: 0;
            outline: none;
            opacity: 0;
            pointer-events: none;
            transform: translateY(10px) scale(0.92);
            transition: opacity 0.2s ease, transform 0.22s cubic-bezier(0.22, 1, 0.36, 1), background 0.16s ease, color 0.16s ease, border-color 0.16s ease;
        }

        :host([data-theme="light"]) .ge-btt-btn {
            box-shadow: 0 4px 14px rgba(0, 0, 0, 0.14);
        }

        .ge-btt-btn.is-visible {
            opacity: 0.74;
            pointer-events: auto;
            transform: translateY(0) scale(1);
        }

        .ge-btt-btn.is-visible:hover,
        .ge-btt-btn.is-visible:focus-visible {
            opacity: 1;
            background: var(--ge-fab-hover);
            color: var(--ge-text);
            border-color: var(--ge-accent);
            transform: translateY(-2px) scale(1);
        }

        .ge-btt-btn.is-visible:active {
            transform: translateY(0) scale(0.96);
        }

        /* 自定义 Tooltip */
        .ge-tooltip {
            position: fixed;
            z-index: 65;
            pointer-events: none;
            user-select: none;
            padding: 7px 12px;
            border-radius: 10px;
            background: #0b0c0e;
            border: 1px solid rgba(255, 255, 255, 0.14);
            box-shadow: 0 8px 24px rgba(0, 0, 0, 0.48);
            color: #f1f3f4;
            font-size: 12.5px;
            font-weight: 500;
            line-height: 1.35;
            white-space: nowrap;
            opacity: 0;
            transform: translateX(5px);
            transition: opacity 0.14s ease, transform 0.16s cubic-bezier(0.22, 1, 0.36, 1);
        }

        :host([data-theme="light"]) .ge-tooltip {
            background: #1f1f1f;
            border-color: rgba(0, 0, 0, 0.12);
            box-shadow: 0 6px 18px rgba(0, 0, 0, 0.22);
            color: #ffffff;
        }

        .ge-tooltip.is-title {
            padding: 8px 12px;
            border-radius: 12px;
            max-width: 260px;
            white-space: normal;
            word-break: break-word;
            line-height: 1.45;
            font-weight: 400;
            background: #e3e3e3;
            border-color: rgba(255, 255, 255, 0.16);
            box-shadow: 0 8px 24px rgba(0, 0, 0, 0.36);
            color: #1f1f1f;
            transform: translateX(-5px);
        }

        :host([data-theme="light"]) .ge-tooltip.is-title {
            background: #202124;
            border-color: rgba(0, 0, 0, 0.12);
            box-shadow: 0 6px 18px rgba(0, 0, 0, 0.22);
            color: #f1f3f4;
        }

        .ge-tooltip.is-visible {
            opacity: 1;
            transform: translateX(0);
        }

        /* 对话导航条与预览卡片 */
        .ge-turn-nav {
            position: fixed;
            left: 16px;
            top: 50%;
            transform: translateY(-50%);
            z-index: 50;
            display: flex;
            flex-direction: column;
            align-items: center;
            gap: 2px;
            padding: 8px 3px;
            max-height: min(68vh, 540px);
            overflow-y: auto;
            overflow-x: hidden;
            scrollbar-width: none;
            opacity: 0;
            pointer-events: none;
            contain: layout style;
            transition: opacity 0.2s ease;
        }

        .ge-turn-nav::-webkit-scrollbar {
            display: none;
        }

        .ge-turn-nav.is-visible {
            opacity: 1;
            pointer-events: auto;
        }

        .ge-turn-nav.is-visible.is-compact {
            opacity: 0.62;
        }

        .ge-turn-nav.is-visible.is-compact:hover,
        .ge-turn-nav.is-visible.is-compact.has-preview {
            opacity: 1;
        }

        .ge-turn-dot-btn {
            width: 22px;
            height: 15px;
            border: none;
            background: transparent;
            padding: 0;
            display: flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            flex-shrink: 0;
            outline: none;
        }

        .ge-turn-dot {
            width: 6px;
            height: 6px;
            border-radius: 9999px;
            background: var(--ge-rail-idle);
            transition: transform 0.15s ease, background 0.16s ease, box-shadow 0.16s ease;
        }

        .ge-turn-bar-btn {
            width: 22px;
            height: 22px;
            border: none;
            background: transparent;
            padding: 0;
            display: flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            flex-shrink: 0;
            outline: none;
        }

        .ge-turn-bar {
            width: 4px;
            height: 16px;
            border-radius: 9999px;
            background: var(--ge-rail-idle);
            transition: width 0.15s ease, height 0.15s ease, background 0.16s ease;
        }

        /* 默认低亮，悬停导航条或展开卡片时整体提亮 */
        .ge-turn-dot-btn.is-active .ge-turn-dot {
            background: var(--ge-rail-idle-active);
        }

        .ge-turn-nav:hover .ge-turn-dot,
        .ge-turn-nav.has-preview .ge-turn-dot,
        .ge-turn-nav:hover .ge-turn-bar,
        .ge-turn-nav.has-preview .ge-turn-bar {
            background: var(--ge-rail-hover);
        }

        .ge-turn-nav:hover .ge-turn-dot-btn.is-active .ge-turn-dot,
        .ge-turn-nav.has-preview .ge-turn-dot-btn.is-active .ge-turn-dot {
            background: var(--ge-rail-active);
            box-shadow: 0 0 6px var(--ge-rail-active-glow);
        }

        /* 悬停项亮度介于普通项与当前项之间 */
        .ge-turn-dot-btn:hover:not(.is-active) .ge-turn-dot,
        .ge-turn-dot-btn:focus-visible:not(.is-active) .ge-turn-dot,
        .ge-turn-dot-btn.is-previewing:not(.is-active) .ge-turn-dot {
            background: var(--ge-rail-pointer);
            transform: scale(1.28);
        }

        .ge-turn-dot-btn.is-active:hover .ge-turn-dot,
        .ge-turn-dot-btn.is-active:focus-visible .ge-turn-dot,
        .ge-turn-dot-btn.is-active.is-previewing .ge-turn-dot {
            background: var(--ge-rail-active);
            transform: scale(1.18);
            box-shadow: 0 0 7px var(--ge-rail-active-glow);
        }

        .ge-turn-bar-btn:hover .ge-turn-bar,
        .ge-turn-bar-btn:focus-visible .ge-turn-bar,
        .ge-turn-bar-btn.is-previewing .ge-turn-bar {
            width: 5px;
            height: 17px;
            background: var(--ge-rail-pointer);
        }

        .ge-turn-card {
            position: fixed;
            z-index: 51;
            width: 280px;
            max-width: calc(100vw - 84px);
            padding: 11px 13px 10px;
            border-radius: 14px;
            background: var(--ge-bg);
            border: 1px solid var(--ge-border-strong);
            box-shadow: var(--ge-shadow);
            color: var(--ge-text);
            cursor: pointer;
            opacity: 0;
            pointer-events: none;
            transform: translateX(-6px);
            transition: opacity 0.15s ease, transform 0.16s cubic-bezier(0.22, 1, 0.36, 1);
            contain: layout style;
            user-select: none;
        }

        .ge-turn-card.is-group {
            width: 296px;
            padding: 12px 10px 9px;
            cursor: default;
        }

        .ge-turn-card.is-right {
            transform: translateX(6px);
        }

        .ge-turn-card.is-visible {
            opacity: 1;
            pointer-events: auto;
            transform: translateX(0);
        }

        .ge-turn-card-single[hidden],
        .ge-turn-card-group[hidden] {
            display: none;
        }

        .ge-turn-card-q {
            font-size: 13px;
            font-weight: 600;
            color: var(--ge-text);
            line-height: 1.45;
            display: -webkit-box;
            -webkit-line-clamp: 2;
            -webkit-box-orient: vertical;
            overflow: hidden;
            word-break: break-word;
        }

        .ge-turn-card-a {
            margin-top: 6px;
            font-size: 12px;
            color: var(--ge-text-muted);
            line-height: 1.5;
            display: -webkit-box;
            -webkit-line-clamp: 3;
            -webkit-box-orient: vertical;
            overflow: hidden;
            word-break: break-word;
        }

        .ge-turn-card-foot {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 12px;
            margin-top: 10px;
            font-size: 11px;
            color: var(--ge-text-muted);
            font-variant-numeric: tabular-nums;
            opacity: 0.82;
        }

        .ge-turn-card-time {
            white-space: nowrap;
        }

        .ge-turn-group-head {
            padding: 0 4px 10px;
        }

        .ge-turn-group-title {
            font-size: 14px;
            font-weight: 600;
            color: var(--ge-text);
            line-height: 1.38;
            word-break: break-word;
        }

        .ge-turn-group-meta {
            margin-top: 4px;
            font-size: 12px;
            color: var(--ge-text-muted);
            font-variant-numeric: tabular-nums;
        }

        .ge-turn-group-list {
            display: flex;
            flex-direction: column;
            gap: 2px;
            max-height: min(328px, calc(100vh - 150px));
            overflow-y: auto;
            overflow-x: hidden;
            padding-right: 2px;
        }

        .ge-turn-group-list::-webkit-scrollbar {
            width: 5px;
        }

        .ge-turn-group-list::-webkit-scrollbar-track {
            background: transparent;
        }

        .ge-turn-group-list::-webkit-scrollbar-thumb {
            background: var(--ge-scroll-thumb);
            border-radius: 9999px;
        }

        .ge-turn-group-list::-webkit-scrollbar-thumb:hover {
            background: var(--ge-scroll-thumb-hover);
        }

        .ge-turn-group-item {
            width: 100%;
            border: none;
            background: transparent;
            color: var(--ge-text);
            border-radius: 8px;
            padding: 6px 6px;
            display: flex;
            align-items: baseline;
            gap: 10px;
            text-align: left;
            cursor: pointer;
            font-family: inherit;
            outline: none;
            transition: background 0.13s ease;
        }

        .ge-turn-group-item:hover,
        .ge-turn-group-item:focus-visible {
            background: var(--ge-bg-hover);
        }

        .ge-turn-group-item-time {
            flex-shrink: 0;
            min-width: 36px;
            font-size: 12px;
            color: var(--ge-text-muted);
            font-variant-numeric: tabular-nums;
            opacity: 0.85;
        }

        .ge-turn-group-item-text {
            flex: 1;
            min-width: 0;
            font-size: 12.5px;
            color: var(--ge-text);
            line-height: 1.4;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
            opacity: 0.92;
        }

        .ge-turn-group-item:hover .ge-turn-group-item-text {
            opacity: 1;
        }

        /* 侧边栏置顶浮层卡片 */
        .ge-pin-pop {
            position: fixed;
            z-index: 60;
            width: 272px;
            max-width: calc(100vw - 300px);
            border-radius: 14px;
            background: var(--ge-bg);
            border: 1px solid var(--ge-border-strong);
            box-shadow: var(--ge-shadow);
            color: var(--ge-text);
            display: flex;
            flex-direction: column;
            overflow: hidden;
            opacity: 0;
            visibility: hidden;
            pointer-events: none;
            transform: translateX(-6px);
            contain: layout style;
            transition: opacity 0.15s ease, transform 0.16s cubic-bezier(0.22, 1, 0.36, 1), visibility 0.15s ease;
        }

        .ge-pin-pop.is-visible {
            opacity: 1;
            visibility: visible;
            pointer-events: auto;
            transform: translateX(0);
        }

        .ge-pin-pop-search {
            display: flex;
            align-items: center;
            gap: 8px;
            padding: 9px 11px;
            border-bottom: 1px solid var(--ge-border);
            flex-shrink: 0;
        }

        .ge-pin-pop-search-icon {
            display: inline-flex;
            align-items: center;
            justify-content: center;
            color: var(--ge-text-muted);
            opacity: 0.78;
            flex-shrink: 0;
        }

        .ge-pin-pop-input {
            flex: 1;
            min-width: 0;
            border: none;
            outline: none;
            background: transparent;
            color: var(--ge-text);
            font-size: 12.5px;
            font-family: inherit;
            line-height: 1.4;
            padding: 0;
        }

        .ge-pin-pop-input::placeholder {
            color: var(--ge-text-muted);
            opacity: 0.7;
        }

        .ge-pin-pop-count {
            font-size: 11px;
            color: var(--ge-text-muted);
            font-variant-numeric: tabular-nums;
            opacity: 0.78;
            flex-shrink: 0;
        }

        .ge-pin-pop-clear {
            width: 18px;
            height: 18px;
            border: none;
            border-radius: 50%;
            background: var(--ge-bg-hover);
            color: var(--ge-text-muted);
            display: none;
            align-items: center;
            justify-content: center;
            padding: 0;
            cursor: pointer;
            flex-shrink: 0;
            transition: background 0.14s ease, color 0.14s ease;
        }

        .ge-pin-pop-clear.is-show {
            display: inline-flex;
        }

        .ge-pin-pop-clear:hover {
            background: var(--ge-border-strong);
            color: var(--ge-text);
        }

        .ge-pin-pop-list {
            position: relative;
            max-height: min(352px, calc(100vh - 108px));
            overflow-y: auto;
            overflow-x: hidden;
            padding: 6px;
            display: flex;
            flex-direction: column;
            gap: 2px;
        }

        .ge-pin-pop-list::-webkit-scrollbar {
            width: 5px;
        }

        .ge-pin-pop-list::-webkit-scrollbar-track {
            background: transparent;
        }

        .ge-pin-pop-list::-webkit-scrollbar-thumb {
            background: var(--ge-scroll-thumb);
            border-radius: 9999px;
        }

        .ge-pin-pop-list::-webkit-scrollbar-thumb:hover {
            background: var(--ge-scroll-thumb-hover);
        }

        .ge-pin-pop-item {
            display: flex;
            align-items: center;
            gap: 2px;
            width: 100%;
            height: 33px;
            padding: 0 4px 0 0;
            border-radius: 8px;
            background: transparent;
            color: var(--ge-text);
            flex-shrink: 0;
            transition: background 0.14s ease, color 0.14s ease;
        }

        .ge-pin-pop-item:hover,
        .ge-pin-pop-item.is-menu-open {
            background: var(--ge-bg-hover);
        }

        .ge-pin-pop-item.is-active {
            background: var(--ge-accent-bg);
            color: var(--ge-accent);
        }

        .ge-pin-pop-item-main {
            flex: 1;
            min-width: 0;
            height: 100%;
            padding: 0 6px 0 10px;
            border: none;
            background: transparent;
            color: inherit;
            font-size: 13px;
            font-weight: 400;
            font-family: inherit;
            text-align: left;
            display: flex;
            align-items: center;
            gap: 8px;
            cursor: pointer;
            outline: none;
        }

        .ge-pin-pop-item.is-active .ge-pin-pop-item-main {
            font-weight: 600;
        }

        .ge-pin-pop-item-more {
            width: 24px;
            height: 24px;
            border: none;
            border-radius: 50%;
            background: transparent;
            color: var(--ge-text-muted);
            padding: 0;
            display: none;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            flex-shrink: 0;
            outline: none;
            transition: background 0.13s ease, color 0.13s ease;
        }

        .ge-pin-pop-item:hover .ge-pin-pop-item-more,
        .ge-pin-pop-item:focus-within .ge-pin-pop-item-more,
        .ge-pin-pop-item.is-menu-open .ge-pin-pop-item-more {
            display: inline-flex;
        }

        .ge-pin-pop-item-more:hover,
        .ge-pin-pop-item.is-menu-open .ge-pin-pop-item-more {
            background: var(--ge-bg-hover);
            color: var(--ge-text);
        }

        .ge-pin-pop-item-dot {
            width: 5px;
            height: 5px;
            border-radius: 50%;
            background: var(--ge-accent);
            flex-shrink: 0;
            display: none;
        }

        .ge-pin-pop-item.is-active .ge-pin-pop-item-dot {
            display: inline-block;
        }

        .ge-pin-pop-item-title {
            flex: 1;
            min-width: 0;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
        }

        .ge-pin-pop-empty {
            padding: 24px 12px;
            text-align: center;
            font-size: 12px;
            color: var(--ge-text-muted);
            opacity: 0.8;
        }

        /* 输入框额度详情卡片 */
        @keyframes ge-spin {
            to { transform: rotate(360deg); }
        }

        .ge-usage-pop {
            position: fixed;
            z-index: 60;
            width: 310px;
            max-width: calc(100vw - 32px);
            padding: 13px 14px 11px;
            border-radius: 14px;
            background: var(--ge-bg);
            border: 1px solid var(--ge-border-strong);
            box-shadow: var(--ge-shadow);
            color: var(--ge-text);
            opacity: 0;
            visibility: hidden;
            pointer-events: none;
            transform: translateY(6px);
            transition: opacity 0.15s ease, transform 0.16s cubic-bezier(0.22, 1, 0.36, 1), visibility 0.15s ease;
            contain: layout style;
            user-select: none;
        }

        .ge-usage-pop.is-visible {
            opacity: 1;
            visibility: visible;
            pointer-events: auto;
            transform: translateY(0);
        }

        .ge-usage-head {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 8px;
            margin-bottom: 10px;
        }

        .ge-usage-title-wrap {
            display: flex;
            align-items: center;
            gap: 6px;
            min-width: 0;
        }

        .ge-usage-title {
            font-size: 12.5px;
            font-weight: 600;
            color: var(--ge-text-muted);
            letter-spacing: 0.2px;
        }

        .ge-usage-tier {
            font-size: 10px;
            font-weight: 600;
            line-height: 15px;
            padding: 0 5px;
            border-radius: 4px;
            background: var(--ge-bg-elevated);
            border: 1px solid var(--ge-border);
            color: var(--ge-text-muted);
            letter-spacing: 0.3px;
        }

        .ge-usage-tier:empty {
            display: none;
        }

        .ge-usage-actions {
            display: flex;
            align-items: center;
            gap: 2px;
            flex-shrink: 0;
        }

        .ge-usage-icon-btn {
            width: 24px;
            height: 24px;
            border: none;
            border-radius: 6px;
            background: transparent;
            color: var(--ge-text-muted);
            display: inline-flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            padding: 0;
            outline: none;
            transition: background 0.14s ease, color 0.14s ease;
        }

        .ge-usage-icon-btn:hover,
        .ge-usage-icon-btn:focus-visible {
            background: var(--ge-bg-hover);
            color: var(--ge-text);
        }

        .ge-usage-icon-btn.is-spinning svg {
            animation: ge-spin 0.8s linear infinite;
        }

        .ge-usage-rows {
            display: flex;
            flex-direction: column;
            gap: 11px;
        }

        .ge-usage-row {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 10px;
        }

        .ge-usage-row-left {
            min-width: 0;
            flex: 1;
        }

        .ge-usage-row-label {
            font-size: 13px;
            font-weight: 500;
            color: var(--ge-text);
            line-height: 1.35;
        }

        .ge-usage-row-reset {
            margin-top: 2px;
            font-size: 11.5px;
            color: var(--ge-text-muted);
            line-height: 1.35;
            white-space: nowrap;
            overflow: hidden;
            text-overflow: ellipsis;
            font-variant-numeric: tabular-nums;
        }

        .ge-usage-row-right {
            display: flex;
            align-items: center;
            gap: 8px;
            flex-shrink: 0;
        }

        .ge-usage-pct {
            font-size: 12.5px;
            font-weight: 500;
            color: var(--ge-text-muted);
            font-variant-numeric: tabular-nums;
            white-space: nowrap;
        }

        .ge-usage-msg {
            font-size: 12px;
            color: var(--ge-text-muted);
            line-height: 1.5;
            padding: 4px 0 2px;
        }

        .ge-usage-sync-btn {
            margin-top: 8px;
            width: 100%;
            height: 30px;
            border-radius: 8px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-bg-elevated);
            color: var(--ge-text);
            font-size: 12px;
            font-family: inherit;
            cursor: pointer;
            transition: background 0.14s ease, border-color 0.14s ease;
        }

        .ge-usage-sync-btn:hover {
            background: var(--ge-bg-hover);
            border-color: var(--ge-accent);
        }

        .ge-usage-foot {
            margin-top: 10px;
            padding-top: 8px;
            border-top: 1px solid var(--ge-border);
            font-size: 11px;
            color: var(--ge-text-muted);
            opacity: 0.78;
            display: flex;
            align-items: center;
            justify-content: space-between;
        }

        .ge-usage-foot:empty {
            display: none;
        }

        /* 弹窗容器 */
        .ge-backdrop {
            position: fixed;
            inset: 0;
            z-index: 2147483645;
            background: transparent;
            pointer-events: none;
            display: none;
            align-items: center;
            justify-content: center;
            padding: 20px;
            opacity: 0;
            transition: opacity 0.18s ease;
        }

        .ge-backdrop.is-open {
            display: flex;
            opacity: 1;
        }

        .ge-modal {
            width: min(760px, 94vw);
            height: min(580px, 86vh);
            background: var(--ge-bg);
            color: var(--ge-text);
            border: 1px solid var(--ge-border-strong);
            border-radius: 14px;
            box-shadow: var(--ge-shadow);
            display: flex;
            flex-direction: column;
            overflow: hidden;
            pointer-events: auto;
            transform: translate3d(var(--ge-modal-x, 0px), calc(var(--ge-modal-y, 0px) + 8px), 0) scale(0.985);
            transition: transform 0.2s cubic-bezier(0.22, 1, 0.36, 1);
        }

        .ge-backdrop.is-open .ge-modal {
            transform: translate3d(var(--ge-modal-x, 0px), var(--ge-modal-y, 0px), 0) scale(1);
        }

        .ge-modal.is-dragging {
            transition: none;
        }

        /* 顶部标题栏（拖拽手柄） */
        .ge-header {
            height: 54px;
            padding: 0 18px 0 20px;
            display: flex;
            align-items: center;
            justify-content: space-between;
            border-bottom: 1px solid var(--ge-border);
            flex-shrink: 0;
            cursor: move;
            user-select: none;
            touch-action: none;
        }

        .ge-header-left {
            display: flex;
            align-items: center;
            gap: 10px;
        }

        .ge-title {
            font-size: 16px;
            font-weight: 600;
            letter-spacing: 0.2px;
        }

        .ge-version-pill {
            font-size: 11px;
            color: var(--ge-accent);
            background: var(--ge-accent-bg);
            padding: 2px 8px;
            border-radius: 999px;
            font-weight: 500;
        }

        .ge-dirty-badge {
            font-size: 11px;
            color: #fbbc04;
            background: rgba(251, 188, 4, 0.14);
            padding: 2px 8px;
            border-radius: 999px;
            display: none;
        }

        .ge-dirty-badge.is-dirty {
            display: inline-block;
        }

        .ge-close-btn {
            width: 32px;
            height: 32px;
            border-radius: 8px;
            border: none;
            background: transparent;
            color: var(--ge-text-muted);
            display: flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            transition: background 0.15s ease, color 0.15s ease;
        }

        .ge-close-btn:hover {
            background: var(--ge-bg-elevated);
            color: var(--ge-text);
        }

        /* 主体双栏 */
        .ge-body {
            flex: 1;
            display: flex;
            min-height: 0;
        }

        /* 左侧导航栏 */
        .ge-sidebar {
            width: 212px;
            background: var(--ge-bg-sidebar);
            border-right: 1px solid var(--ge-border);
            display: flex;
            flex-direction: column;
            justify-content: space-between;
            padding: 14px 10px;
            flex-shrink: 0;
        }

        .ge-nav {
            display: flex;
            flex-direction: column;
            gap: 4px;
        }

        .ge-nav-btn {
            display: flex;
            align-items: center;
            gap: 10px;
            width: 100%;
            padding: 10px 12px;
            border: none;
            border-radius: 8px;
            background: transparent;
            color: var(--ge-text-muted);
            font-size: 13.5px;
            font-weight: 500;
            text-align: left;
            cursor: pointer;
            transition: background 0.15s ease, color 0.15s ease;
        }

        .ge-nav-btn:hover {
            background: var(--ge-bg-elevated);
            color: var(--ge-text);
        }

        .ge-nav-btn.is-active {
            background: var(--ge-accent-bg);
            color: var(--ge-accent);
        }

        .ge-sidebar-footer {
            display: flex;
            flex-direction: column;
            gap: 10px;
            padding-top: 12px;
            border-top: 1px solid var(--ge-border);
        }

        .ge-actions {
            display: flex;
            gap: 8px;
        }

        .ge-btn {
            flex: 1;
            height: 34px;
            border-radius: 8px;
            font-size: 12.5px;
            font-weight: 500;
            cursor: pointer;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-bg-elevated);
            color: var(--ge-text);
            transition: background 0.15s ease, border-color 0.15s ease, opacity 0.15s ease;
            white-space: nowrap;
            padding: 0 10px;
        }

        .ge-btn:hover {
            border-color: var(--ge-accent);
        }

        .ge-btn-primary {
            background: var(--ge-accent-solid);
            border-color: var(--ge-accent-solid);
            color: #ffffff;
        }

        .ge-btn-primary:hover {
            background: var(--ge-accent-solid-hover);
            border-color: var(--ge-accent-solid-hover);
        }

        .ge-btn-danger {
            background: var(--ge-danger-bg);
            border-color: rgba(242, 139, 130, 0.35);
            color: var(--ge-danger);
        }

        .ge-btn-danger:hover {
            border-color: var(--ge-danger);
        }

        /* 右侧内容区 & 统一深浅自适应细滚动条 */
        .ge-content {
            flex: 1;
            padding: 18px 24px 24px;
            overflow-y: auto;
            min-width: 0;
        }

        .ge-content,
        .ge-textarea {
            scrollbar-width: thin;
            scrollbar-color: var(--ge-scroll-thumb) transparent;
        }

        .ge-content::-webkit-scrollbar,
        .ge-textarea::-webkit-scrollbar {
            width: 6px;
            height: 6px;
        }

        .ge-content::-webkit-scrollbar-track,
        .ge-textarea::-webkit-scrollbar-track,
        .ge-content::-webkit-scrollbar-corner,
        .ge-textarea::-webkit-scrollbar-corner {
            background: transparent;
        }

        .ge-content::-webkit-scrollbar-thumb,
        .ge-textarea::-webkit-scrollbar-thumb {
            background: var(--ge-scroll-thumb);
            border-radius: 999px;
        }

        .ge-content::-webkit-scrollbar-thumb:hover,
        .ge-textarea::-webkit-scrollbar-thumb:hover {
            background: var(--ge-scroll-thumb-hover);
        }

        .ge-section-divider {
            display: flex;
            align-items: center;
            gap: 12px;
            margin: 6px 0 16px;
            color: var(--ge-text-muted);
            font-size: 12px;
            font-weight: 600;
            letter-spacing: 0.4px;
        }

        .ge-section-divider::before,
        .ge-section-divider::after {
            content: "";
            flex: 1;
            height: 1px;
            background: var(--ge-border);
        }

        .ge-row {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 16px;
            padding: 12px 0;
            border-bottom: 1px solid var(--ge-border);
        }

        .ge-row:last-child,
        .ge-row:has(+ .ge-section-divider) {
            border-bottom: none;
        }

        .ge-row-col {
            flex-direction: column;
            align-items: stretch;
            gap: 10px;
        }

        .ge-row-top {
            display: flex;
            align-items: center;
            justify-content: space-between;
            gap: 12px;
        }

        .ge-label-group {
            display: flex;
            flex-direction: column;
            gap: 3px;
            min-width: 0;
        }

        .ge-label {
            font-size: 13.5px;
            font-weight: 500;
            color: var(--ge-text);
        }

        .ge-desc {
            font-size: 12px;
            color: var(--ge-text-muted);
            line-height: 1.45;
        }

        /* 开关控件 */
        .ge-switch {
            position: relative;
            width: 42px;
            height: 24px;
            flex-shrink: 0;
            display: inline-block;
            cursor: pointer;
        }

        .ge-switch input {
            opacity: 0;
            width: 0;
            height: 0;
            position: absolute;
        }

        .ge-switch-track {
            position: absolute;
            inset: 0;
            border-radius: 999px;
            background: rgba(154, 160, 166, 0.35);
            transition: background 0.18s ease;
        }

        .ge-switch-thumb {
            position: absolute;
            top: 3px;
            left: 3px;
            width: 18px;
            height: 18px;
            border-radius: 50%;
            background: #ffffff;
            box-shadow: 0 1px 3px rgba(0, 0, 0, 0.35);
            transition: transform 0.18s ease;
        }

        .ge-switch input:checked + .ge-switch-track {
            background: var(--ge-accent-solid);
        }

        .ge-switch input:checked + .ge-switch-track .ge-switch-thumb {
            transform: translateX(18px);
        }

        /* 数值步进器、输入框、下拉框与自定义滑块 */
        .ge-control-inline {
            display: flex;
            align-items: center;
            gap: 8px;
            flex-shrink: 0;
        }

        .ge-stepper {
            display: inline-flex;
            align-items: stretch;
            height: 32px;
            border-radius: 8px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-bg-input);
            overflow: hidden;
            transition: border-color 0.15s ease, box-shadow 0.15s ease;
        }

        .ge-stepper:hover {
            border-color: var(--ge-accent);
        }

        .ge-stepper:focus-within {
            border-color: var(--ge-accent);
            box-shadow: 0 0 0 2px var(--ge-accent-bg);
        }

        .ge-stepper-btn {
            width: 28px;
            border: none;
            background: transparent;
            color: var(--ge-text-muted);
            display: inline-flex;
            align-items: center;
            justify-content: center;
            cursor: pointer;
            padding: 0;
            transition: background 0.14s ease, color 0.14s ease, opacity 0.14s ease;
            user-select: none;
        }

        .ge-stepper-btn:first-child {
            border-right: 1px solid var(--ge-border);
        }

        .ge-stepper-btn:last-child {
            border-left: 1px solid var(--ge-border);
        }

        .ge-stepper-btn:hover:not(:disabled) {
            background: var(--ge-bg-hover);
            color: var(--ge-text);
        }

        .ge-stepper-btn:active:not(:disabled) {
            background: var(--ge-accent-bg);
            color: var(--ge-accent);
        }

        .ge-stepper-btn:disabled {
            opacity: 0.32;
            cursor: not-allowed;
        }

        .ge-stepper-input {
            width: 56px;
            height: 100%;
            border: none;
            background: transparent;
            color: var(--ge-text);
            font-size: 13px;
            font-variant-numeric: tabular-nums;
            text-align: center;
            outline: none;
            padding: 0 4px;
            -moz-appearance: textfield;
        }

        .ge-stepper-input::-webkit-inner-spin-button,
        .ge-stepper-input::-webkit-outer-spin-button {
            -webkit-appearance: none;
            margin: 0;
        }

        .ge-text-input {
            width: 186px;
            height: 32px;
            padding: 0 10px;
            border-radius: 8px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-bg-input);
            color: var(--ge-text);
            font-size: 13px;
            outline: none;
            transition: border-color 0.15s ease, box-shadow 0.15s ease;
        }

        .ge-text-input:hover {
            border-color: var(--ge-accent);
        }

        .ge-text-input:focus {
            border-color: var(--ge-accent);
            box-shadow: 0 0 0 2px var(--ge-accent-bg);
        }

        .ge-chip.is-locked {
            opacity: 0.45;
            cursor: not-allowed;
        }

        .ge-select-wrap {
            position: relative;
            display: inline-flex;
            align-items: center;
            flex-shrink: 0;
        }

        .ge-select-wrap.is-disabled {
            opacity: 0.45;
            cursor: not-allowed;
        }

        .ge-unit-select:disabled,
        .ge-select:disabled {
            cursor: not-allowed;
            pointer-events: none;
        }

        .ge-unit-select,
        .ge-select {
            appearance: none;
            -webkit-appearance: none;
            height: 32px;
            padding: 0 28px 0 10px;
            border-radius: 8px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-bg-input);
            color: var(--ge-text);
            font-size: 13px;
            outline: none;
            cursor: pointer;
            transition: border-color 0.15s ease, box-shadow 0.15s ease;
        }

        .ge-unit-select {
            padding: 0 24px 0 9px;
        }

        .ge-select option,
        .ge-unit-select option {
            background: var(--ge-bg-sidebar);
            color: var(--ge-text);
        }

        .ge-select:hover,
        .ge-unit-select:hover {
            border-color: var(--ge-accent);
        }

        .ge-select:focus,
        .ge-unit-select:focus {
            border-color: var(--ge-accent);
            box-shadow: 0 0 0 2px var(--ge-accent-bg);
        }

        .ge-select-arrow {
            position: absolute;
            right: 8px;
            pointer-events: none;
            color: var(--ge-text-muted);
            display: inline-flex;
            align-items: center;
            justify-content: center;
        }

        .ge-range-row {
            display: flex;
            align-items: center;
            gap: 12px;
            padding: 2px 0;
        }

        .ge-range {
            -webkit-appearance: none;
            appearance: none;
            flex: 1;
            height: 20px;
            background: transparent;
            cursor: pointer;
            outline: none;
            margin: 0;
        }

        .ge-range::-webkit-slider-runnable-track {
            height: 5px;
            border-radius: 999px;
            background: linear-gradient(
                to right,
                var(--ge-accent-solid) 0%,
                var(--ge-accent-solid) var(--ge-range-pct, 50%),
                var(--ge-range-track) var(--ge-range-pct, 50%),
                var(--ge-range-track) 100%
            );
        }

        .ge-range::-webkit-slider-thumb {
            -webkit-appearance: none;
            appearance: none;
            width: 16px;
            height: 16px;
            border-radius: 50%;
            background: var(--ge-accent-solid);
            border: 2px solid var(--ge-bg);
            box-shadow: 0 1px 5px rgba(0, 0, 0, 0.45);
            margin-top: -5.5px;
            transition: transform 0.14s ease, box-shadow 0.14s ease, background 0.14s ease;
        }

        .ge-range:hover::-webkit-slider-thumb {
            transform: scale(1.12);
            background: var(--ge-accent-solid-hover);
        }

        .ge-range:active::-webkit-slider-thumb,
        .ge-range:focus-visible::-webkit-slider-thumb {
            transform: scale(1.16);
            box-shadow: 0 0 0 4px var(--ge-accent-bg), 0 1px 5px rgba(0, 0, 0, 0.45);
        }

        .ge-presets {
            display: flex;
            flex-wrap: wrap;
            gap: 6px;
        }

        .ge-chip {
            height: 24px;
            padding: 0 9px;
            border-radius: 999px;
            border: 1px solid var(--ge-border);
            background: var(--ge-bg-sidebar);
            color: var(--ge-text-muted);
            font-size: 11.5px;
            cursor: pointer;
            transition: all 0.15s ease;
        }

        .ge-chip:hover {
            border-color: var(--ge-accent);
            color: var(--ge-text);
        }

        .ge-chip.is-active {
            background: var(--ge-accent-bg);
            border-color: var(--ge-accent);
            color: var(--ge-accent);
        }

        /* 备份区 */
        .ge-textarea {
            width: 100%;
            min-height: 150px;
            padding: 10px 12px;
            border-radius: 8px;
            border: 1px solid var(--ge-border-strong);
            background: var(--ge-bg-input);
            color: var(--ge-text);
            font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
            font-size: 12px;
            line-height: 1.5;
            resize: vertical;
            outline: none;
        }

        .ge-textarea:focus {
            border-color: var(--ge-accent);
            box-shadow: 0 0 0 2px var(--ge-accent-bg);
        }

        .ge-btn-row {
            display: flex;
            flex-wrap: wrap;
            gap: 8px;
        }

        .ge-btn-row .ge-btn {
            flex: 0 0 auto;
            padding: 0 14px;
        }

        .ge-disabled-block {
            opacity: 0.48;
            pointer-events: none;
        }

        /* Toast 提示 */
        .ge-toast {
            position: fixed;
            left: 50%;
            bottom: 28px;
            transform: translateX(-50%) translateY(16px);
            z-index: 2147483647;
            background: #202124;
            color: #f1f3f4;
            border: 1px solid rgba(255, 255, 255, 0.14);
            padding: 9px 16px;
            border-radius: 999px;
            font-size: 13px;
            box-shadow: 0 8px 28px rgba(0, 0, 0, 0.45);
            opacity: 0;
            pointer-events: none;
            transition: opacity 0.2s ease, transform 0.2s ease;
        }

        .ge-toast.is-show {
            opacity: 1;
            transform: translateX(-50%) translateY(0);
        }
    `;

    function initSettingsUI() {
        if (!document.body) return;
        const oldHost = document.getElementById(UI_HOST_ID);
        if (oldHost) oldHost.remove();

        uiHost = document.createElement('div');
        uiHost.id = UI_HOST_ID;
        document.body.appendChild(uiHost);

        const shadow = uiHost.attachShadow({ mode: 'open' });
        const styleEl = document.createElement('style');
        styleEl.textContent = SHADOW_CSS;
        shadow.appendChild(styleEl);

        const syncTheme = () => {
            const nextTheme = isDarkTheme() ? 'dark' : 'light';
            if (uiHost.getAttribute('data-theme') === nextTheme) return;
            uiHost.setAttribute('data-theme', nextTheme);
            if (usageWidgetApi) usageWidgetApi.refreshTheme();
        };
        syncTheme();

        themeObserver = new MutationObserver(syncTheme);
        themeObserver.observe(document.body, { attributes: true, attributeFilter: ['class'] });

        // Toast
        const toastEl = h('div', { class: 'ge-toast', role: 'status' });
        let toastTimer = null;
        function showToast(msg) {
            toastEl.textContent = msg;
            toastEl.classList.add('is-show');
            if (toastTimer) clearTimeout(toastTimer);
            toastTimer = setTimeout(() => {
                toastEl.classList.remove('is-show');
            }, 2200);
        }

        // 自定义 Tooltip（供右下角常驻按钮与置顶浮层超长标题共用）
        const tooltipEl = h('div', { class: 'ge-tooltip', role: 'tooltip' });
        let tooltipTimer = null;

        function hideTooltip() {
            if (tooltipTimer) {
                clearTimeout(tooltipTimer);
                tooltipTimer = null;
            }
            tooltipEl.classList.remove('is-visible');
        }

        function showTooltip(anchorEl, text, { placement = 'left', variant = 'fab', delayMs = 0, containerRect = null } = {}) {
            if (!anchorEl || !text) {
                hideTooltip();
                return;
            }
            if (tooltipTimer) {
                clearTimeout(tooltipTimer);
                tooltipTimer = null;
            }
            const renderNow = () => {
                if (!anchorEl.isConnected) return;
                tooltipEl.textContent = text;
                tooltipEl.classList.toggle('is-title', variant === 'title');
                tooltipEl.classList.add('is-visible');

                const aRect = anchorEl.getBoundingClientRect();
                const tipW = tooltipEl.offsetWidth || 120;
                const tipH = tooltipEl.offsetHeight || 32;
                let left;
                if (placement === 'right') {
                    const rightEdge = containerRect ? containerRect.right : aRect.right;
                    left = rightEdge + 10;
                    if (left + tipW > window.innerWidth - 12) {
                        const leftEdge = containerRect ? containerRect.left : aRect.left;
                        left = Math.max(12, leftEdge - tipW - 10);
                    }
                } else {
                    left = Math.max(12, Math.round(aRect.left - tipW - 10));
                }
                const top = Math.min(
                    window.innerHeight - tipH - 12,
                    Math.max(12, Math.round(aRect.top + aRect.height / 2 - tipH / 2))
                );
                tooltipEl.style.left = `${Math.round(left)}px`;
                tooltipEl.style.top = `${top}px`;
            };

            if (delayMs > 0) {
                tooltipTimer = setTimeout(() => {
                    tooltipTimer = null;
                    renderNow();
                }, delayMs);
            } else {
                renderNow();
            }
        }

        // 右下角悬浮齿轮按钮（通过坐标监听感应右边缘，避免遮挡原生滚动条）
        const fabBtn = h('button', {
            class: 'ge-fab-btn',
            type: 'button',
            'aria-label': t('fabTitle'),
            onClick: () => {
                hideTooltip();
                openModal();
            },
        }, [ICONS.gear(20)]);
        const fabWrap = h('div', { class: 'ge-fab-wrap' }, [fabBtn]);

        let hideFabTimer = null;
        let isModalOpen = false;
        let isFabVisible = false;
        let isFabHovered = false;
        let isFabFocused = false;
        const triggerGeom = {
            bottom: activeConfig.triggerBottomOffset,
            width: activeConfig.triggerZoneWidth,
            height: activeConfig.triggerZoneHeight,
        };

        function clearHideFabTimer() {
            if (hideFabTimer) {
                clearTimeout(hideFabTimer);
                hideFabTimer = null;
            }
        }

        function setFabVisible(visible) {
            if (isFabVisible === visible) return;
            isFabVisible = visible;
            fabWrap.classList.toggle('is-visible', visible);
        }

        function showFab() {
            if (isModalOpen) return;
            clearHideFabTimer();
            setFabVisible(true);
        }

        function hideFabImmediately() {
            clearHideFabTimer();
            hideTooltip();
            setFabVisible(false);
        }

        function scheduleHideFab() {
            if (isFabHovered || isFabFocused) return;
            if (hideFabTimer || !isFabVisible) return;
            hideFabTimer = setTimeout(() => {
                hideFabTimer = null;
                if (!isFabHovered && !isFabFocused) {
                    hideTooltip();
                    setFabVisible(false);
                }
            }, 320);
        }

        let cachedWinW = window.innerWidth;
        let cachedWinH = window.innerHeight;

        function isInEdgeZone(clientX, clientY) {
            // 用缓存的视口尺寸，避免每次 mousemove 都读 window.innerWidth / innerHeight
            const distRight = cachedWinW - clientX;
            const distBottom = cachedWinH - clientY;
            return distRight >= 0
                && distRight <= triggerGeom.width
                && distBottom >= triggerGeom.bottom
                && distBottom <= triggerGeom.bottom + triggerGeom.height;
        }

        edgeMouseMoveHandler = (e) => {
            if (isModalOpen) return;
            // 按住鼠标键（如拖拽滚动条、划词选中）时不触发弹出
            if (e.buttons !== 0) {
                if (!isFabHovered && isFabVisible) {
                    hideFabImmediately();
                }
                return;
            }
            if (isInEdgeZone(e.clientX, e.clientY) || isFabHovered) {
                showFab();
            } else if (isFabVisible) {
                scheduleHideFab();
            }
        };

        edgeMouseDownHandler = (e) => {
            if (isModalOpen || !isFabVisible) return;
            if (e.target !== uiHost) {
                hideFabImmediately();
            }
        };

        edgeMouseLeaveHandler = () => {
            isFabHovered = false;
            if (!isFabFocused) {
                hideFabImmediately();
            }
        };

        window.addEventListener('mousemove', edgeMouseMoveHandler, { passive: true });
        window.addEventListener('mousedown', edgeMouseDownHandler, { passive: true, capture: true });
        document.addEventListener('mouseleave', edgeMouseLeaveHandler);
        window.addEventListener('blur', edgeMouseLeaveHandler);

        fabWrap.addEventListener('mouseenter', () => {
            isFabHovered = true;
            showFab();
            // 延迟大于 240ms 滑出动画时长，确保在按钮完全停稳后再算位置弹出
            showTooltip(fabBtn, t('fabTitle'), { placement: 'left', variant: 'fab', delayMs: 380 });
        });
        fabWrap.addEventListener('mouseleave', () => {
            isFabHovered = false;
            hideTooltip();
            scheduleHideFab();
        });
        fabBtn.addEventListener('focus', () => {
            isFabFocused = true;
            showFab();
            showTooltip(fabBtn, t('fabTitle'), { placement: 'left', variant: 'fab', delayMs: 380 });
        });
        fabBtn.addEventListener('blur', () => {
            isFabFocused = false;
            hideTooltip();
            scheduleHideFab();
        });

        updateTriggerGeometry = (cfg) => {
            triggerGeom.bottom = cfg.triggerBottomOffset;
            triggerGeom.width = cfg.triggerZoneWidth;
            triggerGeom.height = cfg.triggerZoneHeight;
            uiHost.style.setProperty('--ge-trigger-bottom', `${cfg.triggerBottomOffset}px`);
        };
        updateTriggerGeometry(activeConfig);

        let activeTab = 'display';
        let draft = { ...config };
        let resetConfirmArmed = false;
        let resetConfirmTimer = null;
        let themeBeforeModalOpen = getCurrentGeminiThemeMode();
        let didPreviewTheme = false;

        function clearResetConfirm() {
            resetConfirmArmed = false;
            if (resetConfirmTimer) {
                clearTimeout(resetConfirmTimer);
                resetConfirmTimer = null;
            }
        }

        function uiLang() {
            return resolvePanelLang(isModalOpen ? draft.language : activeConfig.language);
        }

        function tr(key, vars = null) {
            return t(key, vars, uiLang());
        }

        const dirtyBadge = h('span', { class: 'ge-dirty-badge', text: tr('dirtyBadge') });
        const contentArea = h('div', { class: 'ge-content' });
        const navButtons = {};
        const navLabels = {};

        function isDirty() {
            return CONFIG_KEYS.some((k) => draft[k] !== config[k]);
        }

        function updateDirtyUI() {
            dirtyBadge.classList.toggle('is-dirty', isDirty());
        }

        function updateDraft(patch, rerender = false) {
            draft = sanitizeConfig({ ...draft, ...patch });
            updateDirtyUI();
            if (draft.livePreview) {
                applyConfigToPage(draft);
            }
            if (rerender) {
                renderTabContent();
            }
        }

        function createSwitch(checked, onChange) {
            const input = h('input', {
                type: 'checkbox',
                checked: !!checked,
                onChange: (e) => onChange(e.target.checked),
            });
            const thumb = h('span', { class: 'ge-switch-thumb' });
            const track = h('span', { class: 'ge-switch-track' }, [thumb]);
            return h('label', { class: 'ge-switch' }, [input, track]);
        }

        function setRangeProgress(rangeEl, val, min, max) {
            const pct = max > min ? ((val - min) / (max - min)) * 100 : 0;
            rangeEl.style.setProperty('--ge-range-pct', `${Math.max(0, Math.min(100, pct))}%`);
        }

        function createSelect({ className = 'ge-select', options, value, disabled = false, onChange }) {
            const selectEl = h('select', {
                class: className,
                disabled: !!disabled,
                onChange: (e) => onChange(e.target.value),
            }, options.map((opt) => h('option', {
                value: opt.value,
                selected: opt.value === value,
                text: opt.text,
            })));
            const arrow = h('span', { class: 'ge-select-arrow' }, [ICONS.chevronDown(14)]);
            return h('div', { class: `ge-select-wrap${disabled ? ' is-disabled' : ''}` }, [selectEl, arrow]);
        }

        function createNumberStepper({ value, min, max, step = 1, onValueChange }) {
            let current = clampNum(value, min, max, min);
            const input = h('input', {
                class: 'ge-stepper-input',
                type: 'number',
                min,
                max,
                step,
                value: current,
            });
            const decBtn = h('button', {
                class: 'ge-stepper-btn',
                type: 'button',
                'aria-label': tr('stepDec', { n: step }),
            }, [ICONS.minus(12)]);
            const incBtn = h('button', {
                class: 'ge-stepper-btn',
                type: 'button',
                'aria-label': tr('stepInc', { n: step }),
            }, [ICONS.plus(12)]);

            const syncButtons = () => {
                decBtn.disabled = current <= min;
                incBtn.disabled = current >= max;
            };

            const setValue = (rawVal, notify = false) => {
                current = clampNum(rawVal, min, max, current);
                input.value = String(current);
                syncButtons();
                if (notify) onValueChange(current);
            };

            decBtn.addEventListener('click', () => setValue(current - step, true));
            incBtn.addEventListener('click', () => setValue(current + step, true));
            input.addEventListener('change', (e) => setValue(e.target.value, true));
            syncButtons();

            const el = h('div', { class: 'ge-stepper' }, [decBtn, input, incBtn]);
            return { el, input, setValue };
        }

        function renderWidthControl({ label, desc, valueKey, unitKey, presets }) {
            const unit = draft[unitKey];
            const isContent = valueKey === 'contentWidth';
            const min = unit === '%' ? (isContent ? 50 : 40) : (isContent ? 600 : 500);
            const max = unit === '%' ? 100 : 2400;
            const step = unit === '%' ? 1 : 20;

            const rangeInput = h('input', {
                class: 'ge-range',
                type: 'range',
                min,
                max,
                step,
                value: draft[valueKey],
            });
            setRangeProgress(rangeInput, draft[valueKey], min, max);

            const resolvePreset = (p) => (typeof p.getValue === 'function' ? p.getValue() : { v: p.v, u: p.u });

            const syncPresetActive = (val, curUnit) => {
                presetBtns.forEach(({ btn, preset }) => {
                    const target = resolvePreset(preset);
                    btn.classList.toggle('is-active', val === target.v && curUnit === target.u);
                });
            };

            const onValChange = (rawVal) => {
                const clamped = clampNum(rawVal, min, max, draft[valueKey]);
                stepper.setValue(clamped, false);
                rangeInput.value = String(clamped);
                setRangeProgress(rangeInput, clamped, min, max);
                updateDraft({ [valueKey]: clamped }, false);
                syncPresetActive(clamped, draft[unitKey]);
            };

            const stepper = createNumberStepper({
                value: draft[valueKey],
                min,
                max,
                step,
                onValueChange: (val) => onValChange(val),
            });

            rangeInput.addEventListener('input', (e) => onValChange(e.target.value));

            const unitSelect = createSelect({
                className: 'ge-unit-select',
                value: unit,
                options: [
                    { value: 'px', text: 'px' },
                    { value: '%', text: '%' },
                ],
                onChange: (val) => {
                    const nextUnit = val === '%' ? '%' : 'px';
                    const nextVal = nextUnit === '%'
                        ? (isContent ? 85 : 75)
                        : (isContent ? 1200 : 900);
                    updateDraft({ [unitKey]: nextUnit, [valueKey]: nextVal }, true);
                },
            });

            const presetBtns = presets.map((p) => {
                const initTarget = resolvePreset(p);
                const btn = h('button', {
                    class: `ge-chip${draft[valueKey] === initTarget.v && unit === initTarget.u ? ' is-active' : ''}`,
                    type: 'button',
                    text: p.label,
                    onClick: () => {
                        const target = resolvePreset(p);
                        updateDraft({ [unitKey]: target.u, [valueKey]: target.v }, true);
                    },
                });
                return { btn, preset: p };
            });

            return h('div', { class: 'ge-row ge-row-col' }, [
                h('div', { class: 'ge-row-top' }, [
                    h('div', { class: 'ge-label-group' }, [
                        h('div', { class: 'ge-label', text: label }),
                        h('div', { class: 'ge-desc', text: desc }),
                    ]),
                    h('div', { class: 'ge-control-inline' }, [stepper.el, unitSelect]),
                ]),
                h('div', { class: 'ge-range-row' }, [rangeInput]),
                h('div', { class: 'ge-presets' }, presetBtns.map((x) => x.btn)),
            ]);
        }

        function renderRow(label, desc, control) {
            return h('div', { class: 'ge-row' }, [
                h('div', { class: 'ge-label-group' }, [
                    h('div', { class: 'ge-label', text: label }),
                    h('div', { class: 'ge-desc', text: desc }),
                ]),
                control,
            ]);
        }

        function renderStepperRow(label, desc, stepperOpts, unitText) {
            const stepper = createNumberStepper(stepperOpts);
            return renderRow(label, desc, h('div', { class: 'ge-control-inline' }, [
                stepper.el,
                h('span', { class: 'ge-desc', text: unitText }),
            ]));
        }

        function renderTabContent() {
            while (contentArea.firstChild) {
                contentArea.removeChild(contentArea.firstChild);
            }

            if (activeTab === 'display') {
                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secWidth') }));
                contentArea.appendChild(renderRow(
                    tr('wideEnable'),
                    tr('wideEnableDesc'),
                    createSwitch(draft.wideEnabled, (v) => updateDraft({ wideEnabled: v }, true))
                ));

                const subWrap = h('div', { class: draft.wideEnabled ? '' : 'ge-disabled-block' });

                subWrap.appendChild(renderWidthControl({
                    label: tr('contentWidth'),
                    desc: tr('contentWidthDesc'),
                    valueKey: 'contentWidth',
                    unitKey: 'contentWidthUnit',
                    presets: [
                        { label: tr('presetStd'), v: 900, u: 'px' },
                        { label: tr('presetComfy'), v: 1200, u: 'px' },
                        { label: tr('presetWide'), v: 1440, u: 'px' },
                        { label: tr('presetUltra'), v: 92, u: '%' },
                    ],
                }));

                subWrap.appendChild(renderWidthControl({
                    label: tr('inputWidth'),
                    desc: tr('inputWidthDesc'),
                    valueKey: 'inputWidth',
                    unitKey: 'inputWidthUnit',
                    presets: [
                        { label: tr('presetCompact'), v: 760, u: 'px' },
                        { label: tr('presetDefault'), v: 900, u: 'px' },
                        { label: tr('presetWideInput'), v: 1100, u: 'px' },
                        { label: tr('presetMatchContent'), getValue: () => ({ v: draft.contentWidth, u: draft.contentWidthUnit }) },
                    ],
                }));

                subWrap.appendChild(renderRow(
                    tr('tableFix'),
                    tr('tableFixDesc'),
                    createSwitch(draft.tableFixEnabled, (v) => updateDraft({ tableFixEnabled: v }, false))
                ));

                contentArea.appendChild(subWrap);
                contentArea.appendChild(renderRow(
                    tr('longChatOpt'),
                    tr('longChatOptDesc'),
                    createSwitch(draft.longChatOptEnabled, (v) => updateDraft({ longChatOptEnabled: v }, false))
                ));
                return;
            }

            if (activeTab === 'nav') {
                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secNav') }));

                contentArea.appendChild(renderRow(
                    tr('turnNavEnable'),
                    tr('turnNavEnableDesc'),
                    createSwitch(draft.turnNavEnabled, (v) => updateDraft({ turnNavEnabled: v }, true))
                ));

                if (draft.turnNavEnabled) {
                    contentArea.appendChild(renderRow(
                        tr('turnNavPos'),
                        tr('turnNavPosDesc'),
                        createSelect({
                            value: draft.turnNavPosition,
                            options: [
                                { value: 'left', text: tr('turnNavPosLeft') },
                                { value: 'right', text: tr('turnNavPosRight') },
                            ],
                            onChange: (v) => updateDraft({ turnNavPosition: v === 'right' ? 'right' : 'left' }, false),
                        })
                    ));
                }

                contentArea.appendChild(renderRow(
                    tr('backToTopEnable'),
                    tr('backToTopEnableDesc'),
                    createSwitch(draft.backToTopEnabled, (v) => updateDraft({ backToTopEnabled: v }, false))
                ));
                return;
            }

            if (activeTab === 'pin') {
                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secPin') }));
                contentArea.appendChild(renderRow(
                    tr('pinEnable'),
                    tr('pinEnableDesc'),
                    createSwitch(draft.pinCollapseEnabled, (v) => updateDraft({ pinCollapseEnabled: v }, true))
                ));

                const subWrap = h('div', { class: draft.pinCollapseEnabled ? '' : 'ge-disabled-block' });

                subWrap.appendChild(renderRow(
                    tr('pinDisplayMode'),
                    tr('pinDisplayModeDesc'),
                    createSelect({
                        value: draft.pinDisplayMode,
                        options: [
                            { value: 'popover', text: tr('pinModePopover') },
                            { value: 'inline', text: tr('pinModeInline') },
                            { value: 'sections', text: tr('pinModeSections') },
                        ],
                        onChange: (val) => updateDraft({ pinDisplayMode: val }, true),
                    })
                ));

                if (draft.pinDisplayMode === 'popover') {
                    subWrap.appendChild(renderStepperRow(
                        tr('pinPopoverDelay'),
                        tr('pinPopoverDelayDesc'),
                        {
                            value: draft.pinPopoverDelayMs,
                            min: 0,
                            max: 1000,
                            step: 50,
                            onValueChange: (v) => updateDraft({ pinPopoverDelayMs: v }, false),
                        },
                        'ms'
                    ));
                } else if (draft.pinDisplayMode === 'inline') {
                    subWrap.appendChild(renderRow(
                        tr('pinMode'),
                        tr('pinModeDesc'),
                        createSelect({
                            value: draft.pinDefaultMode,
                            options: [
                                { value: 'remember', text: tr('pinModeRemember') },
                                { value: 'collapsed', text: tr('pinModeCollapsed') },
                                { value: 'expanded', text: tr('pinModeExpanded') },
                            ],
                            onChange: (val) => updateDraft({ pinDefaultMode: val }, false),
                        })
                    ));
                }

                subWrap.appendChild(renderStepperRow(
                    tr('maxProbe'),
                    tr('maxProbeDesc'),
                    {
                        value: draft.maxProbeAttempts,
                        min: 0,
                        max: 10,
                        step: 1,
                        onValueChange: (v) => updateDraft({ maxProbeAttempts: v }, false),
                    },
                    tr('unitTimes')
                ));

                subWrap.appendChild(renderStepperRow(
                    tr('probeCooldown'),
                    tr('probeCooldownDesc'),
                    {
                        value: draft.probeCooldownMs,
                        min: 300,
                        max: 2000,
                        step: 50,
                        onValueChange: (v) => updateDraft({ probeCooldownMs: v }, false),
                    },
                    'ms'
                ));

                contentArea.appendChild(subWrap);
                return;
            }

            if (activeTab === 'model') {
                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secModel') }));
                contentArea.appendChild(renderRow(
                    tr('modelEnable'),
                    tr('modelEnableDesc'),
                    createSwitch(draft.modelLockEnabled, (v) => updateDraft({ modelLockEnabled: v }, true))
                ));

                const subWrap = h('div', { class: draft.modelLockEnabled ? '' : 'ge-disabled-block' });

                const formatThinkingOptionLabel = (lv) => {
                    if (lv === 'Low') return tr('thinkLow');
                    if (lv === 'Medium') return tr('thinkMedium');
                    if (lv === 'High') return tr('thinkHigh');
                    return lv;
                };

                const thinkingRowHost = h('div');
                const renderThinkingControl = () => {
                    thinkingRowHost.textContent = '';
                    const cap = findModelCapability(draft.targetModelName);
                    const unsupported = !!(cap && !cap.supportsThinking);
                    const levels = cap && cap.supportsThinking
                        ? [...cap.thinkingLevels]
                        : ['Low', 'Medium', 'High'];
                    if (draft.targetThinkingLevel && !levels.includes(draft.targetThinkingLevel)) {
                        levels.push(draft.targetThinkingLevel);
                    }
                    const options = [
                        { value: '', text: tr('thinkNone') },
                        ...levels.map((lv) => ({ value: lv, text: formatThinkingOptionLabel(lv) })),
                    ];
                    thinkingRowHost.appendChild(renderRow(
                        tr('thinkingLevel'),
                        unsupported ? tr('thinkingNotSupported') : tr('thinkingLevelDesc'),
                        createSelect({
                            value: draft.targetThinkingLevel,
                            disabled: unsupported,
                            options,
                            onChange: (val) => updateDraft({ targetThinkingLevel: val }, false),
                        })
                    ));
                };

                const modelInput = h('input', {
                    class: 'ge-text-input',
                    type: 'text',
                    placeholder: tr('targetModelPlaceholder'),
                    value: draft.targetModelName,
                    onInput: (e) => {
                        updateDraft({ targetModelName: e.target.value }, false);
                        renderThinkingControl();
                    },
                    onChange: (e) => {
                        const clean = e.target.value.trim().slice(0, 60);
                        e.target.value = clean;
                        updateDraft({ targetModelName: clean }, true);
                    },
                });

                const detectBtn = h('button', {
                    class: 'ge-btn',
                    type: 'button',
                    text: tr('detectModels'),
                    style: { flex: '0 0 auto', height: '32px', padding: '0 10px' },
                    onClick: async () => {
                        detectBtn.disabled = true;
                        detectBtn.textContent = tr('detectingModels');
                        try {
                            const found = await readAvailableModelsFromPage();
                            if (found.length > 0) {
                                mergeDetectedModelsIntoCapabilities(found);
                            }
                            showToast(found.length === 0 ? tr('detectNoneToast') : tr('detectCountToast', { n: found.length }));
                            renderTabContent();
                        } finally {
                            detectBtn.disabled = false;
                            detectBtn.textContent = tr('detectModels');
                        }
                    },
                });

                const presetsList = apiModelCapabilities.length > 0
                    ? apiModelCapabilities
                    : [
                        { label: 'Auto', keyword: 'Auto', locked: false },
                        { label: '4 Hydrogen', keyword: 'Hydrogen', locked: false },
                        { label: '4 Neon', keyword: 'Neon', locked: false },
                    ];

                const curKw = extractModelKeyword(draft.targetModelName).core;
                const modelChips = presetsList.map((m) => {
                    const mKw = extractModelKeyword(m.keyword).core;
                    const isActive = !m.locked && curKw && curKw === mKw;
                    return h('button', {
                        class: `ge-chip${isActive ? ' is-active' : ''}${m.locked ? ' is-locked' : ''}`,
                        type: 'button',
                        disabled: !!m.locked,
                        title: m.locked ? tr('modelLockedTip') : tr('modelPickTip', { name: m.keyword }),
                        text: m.locked ? `🔒 ${m.label}` : m.label,
                        onClick: () => {
                            if (!m.locked) updateDraft({ targetModelName: m.keyword }, true);
                        },
                    });
                });

                subWrap.appendChild(
                    h('div', { class: 'ge-row ge-row-col' }, [
                        h('div', { class: 'ge-row-top' }, [
                            h('div', { class: 'ge-label-group' }, [
                                h('div', { class: 'ge-label', text: tr('targetModel') }),
                                h('div', { class: 'ge-desc', text: tr('targetModelDesc') }),
                            ]),
                            h('div', { class: 'ge-control-inline' }, [modelInput, detectBtn]),
                        ]),
                        h('div', { class: 'ge-presets' }, modelChips),
                    ])
                );

                renderThinkingControl();
                subWrap.appendChild(thinkingRowHost);
                contentArea.appendChild(subWrap);

                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secUsage') }));

                contentArea.appendChild(renderRow(
                    tr('usageWidgetEnable'),
                    tr('usageWidgetEnableDesc'),
                    createSwitch(draft.usageWidgetEnabled, (v) => updateDraft({ usageWidgetEnabled: v }, true))
                ));

                if (draft.usageWidgetEnabled) {
                    contentArea.appendChild(renderRow(
                        tr('usageMetric'),
                        tr('usageMetricDesc'),
                        createSelect({
                            value: draft.usageRingMetric,
                            options: [
                                { value: 'five_hourly', text: tr('usageMetric5h') },
                                { value: 'weekly', text: tr('usageMetricWeekly') },
                                { value: 'min', text: tr('usageMetricMin') },
                            ],
                            onChange: (v) => updateDraft({ usageRingMetric: v }, false),
                        })
                    ));
                }
                return;
            }

            if (activeTab === 'general') {
                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secLangTheme') }));

                contentArea.appendChild(renderRow(
                    tr('langLabel'),
                    tr('langDesc'),
                    createSelect({
                        value: draft.language,
                        options: [
                            { value: 'auto', text: tr('langAuto') },
                            { value: 'zh', text: '简体中文' },
                            { value: 'en', text: 'English' },
                        ],
                        onChange: (nextLang) => {
                            updateDraft({ language: nextLang }, false);
                            syncChromeLabels();
                            renderTabContent();
                        },
                    })
                ));

                contentArea.appendChild(renderRow(
                    tr('themeLabel'),
                    tr('themeDesc'),
                    createSelect({
                        value: draft.themeMode,
                        options: [
                            { value: 'default', text: tr('themeDefault') },
                            { value: 'system', text: tr('themeSystem') },
                            { value: 'dark', text: tr('themeDark') },
                            { value: 'light', text: tr('themeLight') },
                        ],
                        onChange: (nextTheme) => {
                            updateDraft({ themeMode: nextTheme }, false);
                            if (draft.livePreview) {
                                if (nextTheme === 'default') {
                                    if (didPreviewTheme) {
                                        applyGeminiThemeMode(themeBeforeModalOpen, { forceFromUI: true });
                                        didPreviewTheme = false;
                                    }
                                } else {
                                    didPreviewTheme = true;
                                    applyGeminiThemeMode(nextTheme, { forceFromUI: true });
                                }
                            }
                        },
                    })
                ));

                contentArea.appendChild(renderRow(
                    tr('livePreview'),
                    tr('livePreviewDesc'),
                    createSwitch(draft.livePreview, (v) => updateDraft({ livePreview: v }, false))
                ));

                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secEdge') }));

                contentArea.appendChild(renderStepperRow(
                    tr('bottomOffset'),
                    tr('bottomOffsetDesc'),
                    {
                        value: draft.triggerBottomOffset,
                        min: 8,
                        max: 300,
                        step: 4,
                        onValueChange: (v) => updateDraft({ triggerBottomOffset: v }, false),
                    },
                    'px'
                ));

                contentArea.appendChild(renderStepperRow(
                    tr('zoneHeight'),
                    tr('zoneHeightDesc'),
                    {
                        value: draft.triggerZoneHeight,
                        min: 48,
                        max: 240,
                        step: 8,
                        onValueChange: (v) => updateDraft({ triggerZoneHeight: v }, false),
                    },
                    'px'
                ));

                contentArea.appendChild(renderStepperRow(
                    tr('zoneWidth'),
                    tr('zoneWidthDesc'),
                    {
                        value: draft.triggerZoneWidth,
                        min: 12,
                        max: 80,
                        step: 4,
                        onValueChange: (v) => updateDraft({ triggerZoneWidth: v }, false),
                    },
                    'px'
                ));
                return;
            }

            if (activeTab === 'backup') {
                contentArea.appendChild(h('div', { class: 'ge-section-divider', text: tr('secBackup') }));
                contentArea.appendChild(
                    h('div', {
                        class: 'ge-desc',
                        style: { marginBottom: '10px' },
                        text: tr('backupDesc'),
                    })
                );

                const jsonBox = h('textarea', {
                    class: 'ge-textarea',
                    spellcheck: false,
                });
                jsonBox.value = JSON.stringify(draft, null, 2);

                const copyBtn = h('button', {
                    class: 'ge-btn',
                    type: 'button',
                    text: tr('copyJson'),
                    onClick: async () => {
                        jsonBox.value = JSON.stringify(draft, null, 2);
                        try {
                            await navigator.clipboard.writeText(jsonBox.value);
                            showToast(tr('toastCopied'));
                        } catch (e) {
                            jsonBox.select();
                            document.execCommand('copy');
                            showToast(tr('toastCopied'));
                        }
                    },
                });

                const importBtn = h('button', {
                    class: 'ge-btn ge-btn-primary',
                    type: 'button',
                    text: tr('importPreview'),
                    onClick: () => {
                        try {
                            const parsed = JSON.parse(jsonBox.value);
                            updateDraft(parsed, false);
                            syncChromeLabels();
                            renderTabContent();
                            showToast(tr('toastImported'));
                        } catch (e) {
                            showToast(tr('toastJsonErr'));
                        }
                    },
                });

                const resetBtn = h('button', {
                    class: 'ge-btn ge-btn-danger',
                    type: 'button',
                    text: resetConfirmArmed ? tr('resetConfirm') : tr('resetDefault'),
                    onClick: () => {
                        if (!resetConfirmArmed) {
                            resetConfirmArmed = true;
                            resetBtn.textContent = tr('resetConfirm');
                            resetConfirmTimer = setTimeout(() => {
                                resetConfirmTimer = null;
                                resetConfirmArmed = false;
                                resetBtn.textContent = tr('resetDefault');
                            }, 3500);
                            return;
                        }
                        clearResetConfirm();
                        updateDraft({ ...DEFAULT_CONFIG }, false);
                        syncChromeLabels();
                        renderTabContent();
                        showToast(tr('toastReset'));
                    },
                });

                contentArea.appendChild(jsonBox);
                contentArea.appendChild(
                    h('div', { class: 'ge-btn-row', style: { marginTop: '12px' } }, [
                        copyBtn,
                        importBtn,
                        resetBtn,
                    ])
                );
            }
        }

        function setTab(tabId) {
            activeTab = tabId;
            clearResetConfirm();
            Object.entries(navButtons).forEach(([id, btn]) => {
                btn.classList.toggle('is-active', id === tabId);
            });
            renderTabContent();
        }

        const tabs = [
            { id: 'display', labelKey: 'tabDisplay', icon: ICONS.width(16) },
            { id: 'nav', labelKey: 'tabNav', icon: ICONS.compass(16) },
            { id: 'pin', labelKey: 'tabPin', icon: ICONS.pin(16) },
            { id: 'model', labelKey: 'tabModel', icon: ICONS.sparkles(16) },
            { id: 'general', labelKey: 'tabGeneral', icon: ICONS.sliders(16) },
            { id: 'backup', labelKey: 'tabBackup', icon: ICONS.backup(16) },
        ];

        const navEl = h('div', { class: 'ge-nav' }, tabs.map((tab) => {
            const labelSpan = h('span', { text: tr(tab.labelKey) });
            const btn = h('button', {
                class: `ge-nav-btn${tab.id === activeTab ? ' is-active' : ''}`,
                type: 'button',
                onClick: () => setTab(tab.id),
            }, [tab.icon, labelSpan]);
            navButtons[tab.id] = btn;
            navLabels[tab.id] = { span: labelSpan, key: tab.labelKey };
            return btn;
        }));

        function handleSave(shouldReload) {
            const prevModelSig = `${config.modelLockEnabled}|${config.targetModelName}|${config.targetThinkingLevel}`;
            config = saveConfig(draft);
            const nextModelSig = `${config.modelLockEnabled}|${config.targetModelName}|${config.targetThinkingLevel}`;
            applyConfigToPage(config);
            updateDirtyUI();
            syncChromeLabels();
            if (config.themeMode !== 'default') {
                preApplyThemeStorage(config.themeMode);
            }
            if (shouldReload) {
                didPreviewTheme = false;
                showToast(tr('toastSavedReload'));
                setTimeout(() => window.location.reload(), 180);
            } else {
                didPreviewTheme = false;
                closeModal(false);
                showToast(tr('toastSaved'));
                if (config.themeMode !== 'default') {
                    userManualThemeOverride = false;
                    applyGeminiThemeMode(config.themeMode, { forceFromUI: true });
                }
                // 若当前正停留在空白新对话页且模型配置发生变化，立即生效一次；已有历史会话不干预
                if (config.modelLockEnabled && isNewChatUrl() && prevModelSig !== nextModelSig) {
                    userManualOverrideSessionId = -1;
                    triggerNewChatModelAlignment(120);
                }
            }
        }

        const saveBtn = h('button', {
            class: 'ge-btn',
            type: 'button',
            text: tr('save'),
            onClick: () => handleSave(false),
        });

        const saveReloadBtn = h('button', {
            class: 'ge-btn ge-btn-primary',
            type: 'button',
            text: tr('saveAndReload'),
            onClick: () => handleSave(true),
        });

        const sidebarEl = h('div', { class: 'ge-sidebar' }, [
            navEl,
            h('div', { class: 'ge-sidebar-footer' }, [
                h('div', { class: 'ge-actions' }, [saveBtn, saveReloadBtn]),
            ]),
        ]);

        const closeBtn = h('button', {
            class: 'ge-close-btn',
            type: 'button',
            'aria-label': tr('closeAria'),
            onClick: () => closeModal(true),
        }, [ICONS.close(18)]);

        const titleSpan = h('span', { class: 'ge-title', text: tr('modalTitle') });

        const headerEl = h('div', { class: 'ge-header' }, [
            h('div', { class: 'ge-header-left' }, [
                ICONS.gear(18),
                titleSpan,
                h('span', { class: 'ge-version-pill', text: `v${SCRIPT_VERSION}` }),
                dirtyBadge,
            ]),
            closeBtn,
        ]);

        const modalEl = h('div', {
            class: 'ge-modal',
            role: 'dialog',
            'aria-modal': 'false',
            'aria-label': tr('modalTitle'),
        }, [
            headerEl,
            h('div', { class: 'ge-body' }, [sidebarEl, contentArea]),
        ]);

        const backdropEl = h('div', {
            class: 'ge-backdrop',
        }, [modalEl]);

        let modalOffsetX = 0;
        let modalOffsetY = 0;
        let dragState = null;

        function setModalOffset(x, y) {
            modalOffsetX = Math.round(x);
            modalOffsetY = Math.round(y);
            modalEl.style.setProperty('--ge-modal-x', `${modalOffsetX}px`);
            modalEl.style.setProperty('--ge-modal-y', `${modalOffsetY}px`);
        }

        function clampModalOffset(x, y) {
            const w = modalEl.offsetWidth || 760;
            const h = modalEl.offsetHeight || 580;
            const baseLeft = (window.innerWidth - w) / 2;
            const baseTop = (window.innerHeight - h) / 2;
            const pad = 8;
            const minX = -Math.max(0, baseLeft - pad);
            const maxX = Math.max(0, window.innerWidth - (baseLeft + w) - pad);
            const minY = -Math.max(0, baseTop - pad);
            const maxY = Math.max(0, window.innerHeight - (baseTop + h) - pad);
            return {
                x: Math.min(maxX, Math.max(minX, x)),
                y: Math.min(maxY, Math.max(minY, y)),
            };
        }

        function onModalDragMove(e) {
            if (!dragState) return;
            const next = clampModalOffset(
                dragState.originX + (e.clientX - dragState.startX),
                dragState.originY + (e.clientY - dragState.startY)
            );
            setModalOffset(next.x, next.y);
        }

        function stopModalDrag() {
            if (!dragState) return;
            dragState = null;
            modalEl.classList.remove('is-dragging');
            window.removeEventListener('mousemove', onModalDragMove);
            window.removeEventListener('mouseup', stopModalDrag);
            window.removeEventListener('blur', stopModalDrag);
        }

        headerEl.addEventListener('mousedown', (e) => {
            if (e.button !== 0) return;
            if (e.target && typeof e.target.closest === 'function' && e.target.closest('button, a, input')) return;
            e.preventDefault();
            dragState = {
                startX: e.clientX,
                startY: e.clientY,
                originX: modalOffsetX,
                originY: modalOffsetY,
            };
            modalEl.classList.add('is-dragging');
            window.addEventListener('mousemove', onModalDragMove);
            window.addEventListener('mouseup', stopModalDrag);
            window.addEventListener('blur', stopModalDrag);
        });

        function syncChromeLabels() {
            const lang = uiLang();
            titleSpan.textContent = t('modalTitle', null, lang);
            modalEl.setAttribute('aria-label', t('modalTitle', null, lang));
            dirtyBadge.textContent = t('dirtyBadge', null, lang);
            closeBtn.setAttribute('aria-label', t('closeAria', null, lang));
            saveBtn.textContent = t('save', null, lang);
            saveReloadBtn.textContent = t('saveAndReload', null, lang);
            fabBtn.setAttribute('aria-label', t('fabTitle'));
            if (backToTopBtn) {
                backToTopBtn.setAttribute('aria-label', t('backToTopTitle'));
            }
            Object.values(navLabels).forEach(({ span, key }) => {
                span.textContent = t(key, null, lang);
            });
        }

        function openModal() {
            if (isModalOpen) {
                setModalOffset(0, 0);
                return;
            }
            syncTheme();
            draft = { ...config };
            clearResetConfirm();
            stopModalDrag();
            setModalOffset(0, 0);
            themeBeforeModalOpen = getCurrentGeminiThemeMode();
            didPreviewTheme = false;
            isModalOpen = true;
            isFabHovered = false;
            hideFabImmediately();
            hideTurnCardNow();
            if (pinPopoverApi) pinPopoverApi.closeNow();
            if (usageWidgetApi) usageWidgetApi.closeNow();
            updateDirtyUI();
            syncChromeLabels();
            renderTabContent();
            backdropEl.classList.add('is-open');
        }

        function closeModal(revertUnsaved) {
            if (!isModalOpen) return;
            stopModalDrag();
            isModalOpen = false;
            clearResetConfirm();
            backdropEl.classList.remove('is-open');
            if (revertUnsaved) {
                draft = { ...config };
                applyConfigToPage(config);
                syncChromeLabels();
                if (didPreviewTheme) {
                    didPreviewTheme = false;
                    applyGeminiThemeMode(themeBeforeModalOpen, { forceFromUI: true });
                }
            }
        }

        openSettingsModal = openModal;

        keydownHandler = (e) => {
            // 只响应真实键盘按下，忽略脚本关菜单时派发的合成 Escape
            if (!e.isTrusted || isAutoSwitchingModel || isAutoSwitchingTheme) return;
            if (e.key === 'Escape') {
                if (isModalOpen) {
                    e.stopPropagation();
                    closeModal(true);
                } else if (pinPopoverApi && pinPopoverApi.isOpen()) {
                    if (pinPopoverApi.isNativeMenuOpen()) return;
                    e.stopPropagation();
                    pinPopoverApi.closeNow();
                } else if (usageWidgetApi && usageWidgetApi.isOpen()) {
                    e.stopPropagation();
                    usageWidgetApi.closeNow();
                }
            }
        };
        window.addEventListener('keydown', keydownHandler, true);

        // 对话导航条与回到顶部
        const TURN_FOLD_THRESHOLD = 18;
        const TURN_GROUP_MAX = 20;
        const TURN_SINGLE_SEGMENT_MAX = 18;
        const TURN_SESSION_GAP_MS = 2 * 60 * 60 * 1000;
        const BACK_TO_TOP_THRESHOLD = 360;

        const backToTopBtn = h('button', {
            class: 'ge-btt-btn',
            type: 'button',
            'aria-label': t('backToTopTitle'),
            onMouseenter: () => showTooltip(backToTopBtn, t('backToTopTitle'), { placement: 'left', variant: 'fab', delayMs: 260 }),
            onMouseleave: () => hideTooltip(),
            onFocus: () => showTooltip(backToTopBtn, t('backToTopTitle'), { placement: 'left', variant: 'fab', delayMs: 260 }),
            onBlur: () => hideTooltip(),
            onClick: () => {
                hideTooltip();
                releaseJumpLock();
                const scroller = getChatScroller();
                if (scroller) {
                    scroller.scrollTo({ top: 0, behavior: 'smooth' });
                } else {
                    window.scrollTo({ top: 0, behavior: 'smooth' });
                }
            },
        }, [ICONS.arrowUp(17)]);

        const turnNavEl = h('nav', { class: 'ge-turn-nav', 'aria-label': t('turnNavEnable') });
        const turnCardQEl = h('div', { class: 'ge-turn-card-q' });
        const turnCardAEl = h('div', { class: 'ge-turn-card-a' });
        const turnCardPosEl = h('span', { class: 'ge-turn-card-pos' });
        const turnCardTimeEl = h('span', { class: 'ge-turn-card-time' });
        const turnCardSingleEl = h('div', { class: 'ge-turn-card-single' }, [
            turnCardQEl,
            turnCardAEl,
            h('div', { class: 'ge-turn-card-foot' }, [turnCardPosEl, turnCardTimeEl]),
        ]);

        const turnGroupTitleEl = h('div', { class: 'ge-turn-group-title' });
        const turnGroupMetaEl = h('div', { class: 'ge-turn-group-meta' });
        const turnGroupListEl = h('div', { class: 'ge-turn-group-list' });
        const turnCardGroupEl = h('div', { class: 'ge-turn-card-group', hidden: true }, [
            h('div', { class: 'ge-turn-group-head' }, [turnGroupTitleEl, turnGroupMetaEl]),
            turnGroupListEl,
        ]);

        const turnCardEl = h('div', { class: 'ge-turn-card' }, [
            turnCardSingleEl,
            turnCardGroupEl,
        ]);

        let turnContainers = [];
        let turnGroups = [];
        let activeGroupIndex = -1;
        let turnDotBtns = new Map();
        let turnBarBtns = new Map();
        let lastTurnSignature = '';
        let seenTurnPath = '';
        let seenTurnIds = new Set();
        let seenTurnCount = 0;
        let activeTurnIndex = -1;
        let previewTurnIndex = -1;
        let previewGroupIndex = -1;
        let previewAnchorBtn = null;
        let isTurnCardHovered = false;
        let turnCardHideTimer = null;
        let turnNavSyncTimer = null;
        let isJumpLocked = false;
        let jumpTargetNode = null;
        let jumpIdleTimer = null;
        let jumpMaxTimer = null;
        let jumpCleanupFns = [];
        let boundChatScroller = null;
        let boundSideForNav = null;
        let turnResizeObserver = null;
        let turnIO = null;
        let observedTurnSet = new WeakSet();
        const visibleTurnSet = new Set();
        const turnIndexMap = new WeakMap();
        let scrollThrottleTimer = null;
        let lastBackToTopVisible = false;
        let lastNavLeft = '';
        let lastNavCompact = null;
        let lastNavRight = null;

        // 按按钮在导航条内的序号估算位置并改 scrollTop，避免 scrollIntoView 触发回流
        function scrollTurnDotIntoRailView(dotBtn) {
            if (!dotBtn || !turnNavEl.isConnected) return;
            const idxInRail = Array.prototype.indexOf.call(turnNavEl.children, dotBtn);
            if (idxInRail < 0) return;
            const itemH = 17; // 15px 按钮 + 2px gap
            const approxTop = 8 + idxInRail * itemH;
            const viewH = turnNavEl.clientHeight || 360;
            const curTop = turnNavEl.scrollTop;
            if (approxTop < curTop) {
                turnNavEl.scrollTop = Math.max(0, approxTop - itemH);
            } else if (approxTop + itemH > curTop + viewH) {
                turnNavEl.scrollTop = approxTop + itemH - viewH + itemH;
            }
        }

        function getTurnTimestampMs(container) {
            if (!container) return 0;
            const local = turnLocalTimestamps.get(container);
            if (local) return local;
            const shortId = getTurnId(container);
            return shortId ? (turnTimestamps.get(shortId) || 0) : 0;
        }

        function isSameLocalDay(msA, msB) {
            const a = new Date(msA);
            const b = new Date(msB);
            return a.getFullYear() === b.getFullYear()
                && a.getMonth() === b.getMonth()
                && a.getDate() === b.getDate();
        }

        function splitRangeBalanced(start, end, maxSize) {
            const len = end - start + 1;
            if (len <= maxSize) return [{ start, end }];
            const count = Math.ceil(len / maxSize);
            const base = Math.floor(len / count);
            const extra = len % count;
            const out = [];
            let cursor = start;
            for (let i = 0; i < count; i++) {
                const size = base + (i < extra ? 1 : 0);
                out.push({ start: cursor, end: cursor + size - 1 });
                cursor += size;
            }
            return out;
        }

        function computeTurnGroups(containers) {
            const n = containers.length;
            if (n === 0) return [];
            if (n <= TURN_FOLD_THRESHOLD) {
                return [{ start: 0, end: n - 1 }];
            }

            // 优先在跨天或间隔 >= 2 小时处分段，避免稀疏单轮日碎片化
            const rawSegments = [];
            let segStart = 0;
            let prevTs = getTurnTimestampMs(containers[0]);
            for (let i = 1; i < n; i++) {
                const ts = getTurnTimestampMs(containers[i]);
                if (prevTs > 0 && ts > 0) {
                    const gap = ts - prevTs;
                    if (gap >= TURN_SESSION_GAP_MS || !isSameLocalDay(prevTs, ts)) {
                        rawSegments.push({ start: segStart, end: i - 1 });
                        segStart = i;
                    }
                }
                if (ts > 0) prevTs = ts;
            }
            rawSegments.push({ start: segStart, end: n - 1 });

            // 合并相邻的极短碎片段（如多天每天仅 1~2 轮）
            const merged = [];
            for (const seg of rawSegments) {
                const segLen = seg.end - seg.start + 1;
                const prev = merged[merged.length - 1];
                if (prev && prev.tiny && segLen < 3 && (prev.end - prev.start + 1) + segLen <= TURN_GROUP_MAX) {
                    prev.end = seg.end;
                    continue;
                }
                merged.push({ start: seg.start, end: seg.end, tiny: segLen < 3 });
            }

            const maxPerChunk = merged.length === 1 ? TURN_SINGLE_SEGMENT_MAX : TURN_GROUP_MAX;
            const groups = [];
            for (const seg of merged) {
                groups.push(...splitRangeBalanced(seg.start, seg.end, maxPerChunk));
            }
            return groups;
        }

        function findGroupIndex(groups, turnIndex) {
            if (!groups.length) return -1;
            const target = turnIndex >= 0 ? turnIndex : (groups[groups.length - 1].end);
            for (let i = 0; i < groups.length; i++) {
                if (target >= groups[i].start && target <= groups[i].end) return i;
            }
            return groups.length - 1;
        }

        function getGroupTimeBounds(group) {
            let firstMs = 0;
            let lastMs = 0;
            for (let i = group.start; i <= group.end; i++) {
                const ms = getTurnTimestampMs(turnContainers[i]);
                if (ms > 0) {
                    if (!firstMs) firstMs = ms;
                    lastMs = ms;
                }
            }
            return { firstMs, lastMs };
        }

        function getChatScroller(forceRefresh = false) {
            if (!forceRefresh && boundChatScroller && boundChatScroller.isConnected) {
                return boundChatScroller;
            }
            return findChatScroller();
        }

        function normalizePreviewText(str, maxLen) {
            const clean = (str || '').replace(/\s+/g, ' ').trim();
            if (!clean) return '';
            return clean.length > maxLen ? `${clean.slice(0, maxLen).trimEnd()}…` : clean;
        }

        function extractQueryPreview(container) {
            const lines = container.querySelectorAll('user-query .query-text-line, [data-test-id="user-query"] .query-text-line');
            if (lines.length) {
                const parts = [];
                let len = 0;
                for (const line of lines) {
                    const txt = (line.textContent || '').trim();
                    if (!txt) continue;
                    parts.push(txt);
                    len += txt.length;
                    if (len >= 160) break;
                }
                const joined = normalizePreviewText(parts.join(' '), 140);
                if (joined) return joined;
            }
            const qBox = container.querySelector('user-query .query-text, [data-test-id="user-query"] .query-text, user-query, [data-test-id="user-query"]');
            if (qBox) {
                const parts = [];
                const walker = document.createTreeWalker(qBox, NodeFilter.SHOW_TEXT);
                let node;
                let len = 0;
                while ((node = walker.nextNode())) {
                    const parent = node.parentElement;
                    if (parent && parent.closest('.cdk-visually-hidden')) continue;
                    const txt = (node.nodeValue || '').trim();
                    if (!txt) continue;
                    parts.push(txt);
                    len += txt.length;
                    if (len >= 160) break;
                }
                const joined = normalizePreviewText(parts.join(' '), 140);
                if (joined) return joined;
            }
            return t('turnNoPrompt');
        }

        function extractReplyPreview(container) {
            const mdRoot = container.querySelector('model-response message-content .markdown, model-response message-content .md-content, model-response message-content, [data-test-id="model-response"] .markdown, [data-test-id="model-response"] .md-content, [data-test-id="model-response"]');
            if (!mdRoot) return t('turnNoReply');
            const parts = [];
            let len = 0;
            const children = mdRoot.children;
            if (children && children.length) {
                for (const child of children) {
                    const tag = child.tagName ? child.tagName.toLowerCase() : '';
                    if (tag === 'model-thoughts' || tag === 'thinking-overlay' || tag === 'sources-carousel-inline') continue;
                    const txt = (child.textContent || '').replace(/\s+/g, ' ').trim();
                    if (!txt) continue;
                    parts.push(txt);
                    len += txt.length;
                    if (len >= 220) break;
                }
            }
            const joined = normalizePreviewText(parts.length ? parts.join(' ') : mdRoot.textContent, 180);
            return joined || t('turnNoReply');
        }

        function clearTurnCardHideTimer() {
            if (turnCardHideTimer) {
                clearTimeout(turnCardHideTimer);
                turnCardHideTimer = null;
            }
        }

        function clearPreviewHighlight() {
            if (previewAnchorBtn) {
                previewAnchorBtn.classList.remove('is-previewing');
                previewAnchorBtn = null;
            }
        }

        function hideTurnCardNow() {
            clearTurnCardHideTimer();
            clearPreviewHighlight();
            previewTurnIndex = -1;
            previewGroupIndex = -1;
            isTurnCardHovered = false;
            turnNavEl.classList.remove('has-preview');
            turnCardEl.classList.remove('is-visible');
        }

        function scheduleTurnCardHide() {
            clearTurnCardHideTimer();
            turnCardHideTimer = setTimeout(() => {
                turnCardHideTimer = null;
                if (!isTurnCardHovered) {
                    hideTurnCardNow();
                }
            }, 160);
        }

        function positionTurnCard(anchorEl) {
            const isRight = activeConfig.turnNavPosition === 'right';
            turnCardEl.classList.toggle('is-right', isRight);
            const navRect = turnNavEl.getBoundingClientRect();
            const anchorRect = (anchorEl || turnNavEl).getBoundingClientRect();
            const cardWidth = turnCardEl.offsetWidth || (turnCardEl.classList.contains('is-group') ? 296 : 280);
            const cardLeft = isRight
                ? Math.min(window.innerWidth - cardWidth - 16, Math.max(16, Math.round(navRect.left - cardWidth - 10)))
                : Math.min(window.innerWidth - cardWidth - 16, Math.max(16, Math.round(navRect.right + 10)));
            turnCardEl.style.left = `${cardLeft}px`;
            turnCardEl.classList.add('is-visible');

            const cardHeight = turnCardEl.offsetHeight || 128;
            const centerY = anchorRect.top + anchorRect.height / 2;
            const top = Math.min(
                window.innerHeight - cardHeight - 16,
                Math.max(16, Math.round(centerY - cardHeight / 2))
            );
            turnCardEl.style.top = `${top}px`;
        }

        function showTurnCard(index, dotBtn) {
            if (index < 0 || index >= turnContainers.length) return;
            clearTurnCardHideTimer();
            clearPreviewHighlight();
            previewTurnIndex = index;
            previewGroupIndex = -1;
            previewAnchorBtn = dotBtn || turnDotBtns.get(index) || null;
            if (previewAnchorBtn) previewAnchorBtn.classList.add('is-previewing');
            turnNavEl.classList.add('has-preview');

            const container = turnContainers[index];
            const total = turnContainers.length;
            const turnNum = index + 1;
            const tsMs = getTurnTimestampMs(container);

            turnCardEl.classList.remove('is-group');
            turnCardSingleEl.hidden = false;
            turnCardGroupEl.hidden = true;

            turnCardQEl.textContent = extractQueryPreview(container);
            turnCardAEl.textContent = extractReplyPreview(container);
            turnCardPosEl.textContent = t('turnPosition', { n: turnNum, total });
            turnCardTimeEl.textContent = tsMs ? formatTurnTime(tsMs) : '';

            positionTurnCard(previewAnchorBtn);
        }

        function renderTurnGroupCardContent(groupIndex) {
            const group = turnGroups[groupIndex];
            if (!group) return;
            const count = group.end - group.start + 1;
            const startNum = group.start + 1;
            const endNum = group.end + 1;
            const { firstMs, lastMs } = getGroupTimeBounds(group);
            const timeRange = firstMs ? formatGroupTimeRange(firstMs, lastMs) : '';

            if (timeRange) {
                turnGroupTitleEl.textContent = timeRange;
                turnGroupMetaEl.textContent = t('turnGroupMeta', { start: startNum, end: endNum, count });
            } else {
                turnGroupTitleEl.textContent = t('turnGroupRange', { start: startNum, end: endNum });
                turnGroupMetaEl.textContent = t('turnGroupCount', { count });
            }

            turnGroupListEl.textContent = '';
            const frag = document.createDocumentFragment();
            for (let idx = group.start; idx <= group.end; idx++) {
                const container = turnContainers[idx];
                const tsMs = getTurnTimestampMs(container);
                const timeLabel = tsMs ? formatTurnHM(tsMs) : `#${idx + 1}`;
                const promptText = extractQueryPreview(container);
                const itemBtn = h('button', {
                    class: 'ge-turn-group-item',
                    type: 'button',
                    onClick: (e) => {
                        e.stopPropagation();
                        jumpToTurn(idx);
                    },
                }, [
                    h('span', { class: 'ge-turn-group-item-time', text: timeLabel }),
                    h('span', { class: 'ge-turn-group-item-text', text: promptText }),
                ]);
                frag.appendChild(itemBtn);
            }
            turnGroupListEl.appendChild(frag);
            turnGroupListEl.scrollTop = 0;
        }

        function showTurnGroupCard(groupIndex, barBtn) {
            if (groupIndex < 0 || groupIndex >= turnGroups.length) return;
            clearTurnCardHideTimer();
            clearPreviewHighlight();
            previewTurnIndex = -1;
            previewGroupIndex = groupIndex;
            previewAnchorBtn = barBtn || turnBarBtns.get(groupIndex) || null;
            if (previewAnchorBtn) previewAnchorBtn.classList.add('is-previewing');
            turnNavEl.classList.add('has-preview');

            turnCardEl.classList.add('is-group');
            turnCardSingleEl.hidden = true;
            turnCardGroupEl.hidden = false;

            renderTurnGroupCardContent(groupIndex);
            positionTurnCard(previewAnchorBtn);
        }

        function renderTurnRail() {
            turnDotBtns.clear();
            turnBarBtns.clear();
            turnNavEl.textContent = '';

            const frag = document.createDocumentFragment();
            turnGroups.forEach((group, gi) => {
                const isExpanded = gi === activeGroupIndex || group.start === group.end;
                if (isExpanded) {
                    for (let idx = group.start; idx <= group.end; idx++) {
                        const btn = h('button', {
                            class: idx === activeTurnIndex ? 'ge-turn-dot-btn is-active' : 'ge-turn-dot-btn',
                            type: 'button',
                            'aria-label': t('turnJumpTip', { n: idx + 1 }),
                            onClick: () => jumpToTurn(idx),
                            onMouseenter: () => showTurnCard(idx, btn),
                            onMouseleave: () => scheduleTurnCardHide(),
                            onFocus: () => showTurnCard(idx, btn),
                            onBlur: () => scheduleTurnCardHide(),
                        }, [h('span', { class: 'ge-turn-dot' })]);
                        turnDotBtns.set(idx, btn);
                        frag.appendChild(btn);
                    }
                } else {
                    const count = group.end - group.start + 1;
                    const barBtn = h('button', {
                        class: 'ge-turn-bar-btn',
                        type: 'button',
                        'aria-label': t('turnGroupTip', { start: group.start + 1, end: group.end + 1, count }),
                        onClick: () => jumpToTurn(group.start),
                        onMouseenter: () => showTurnGroupCard(gi, barBtn),
                        onMouseleave: () => scheduleTurnCardHide(),
                        onFocus: () => showTurnGroupCard(gi, barBtn),
                        onBlur: () => scheduleTurnCardHide(),
                    }, [h('span', { class: 'ge-turn-bar' })]);
                    turnBarBtns.set(gi, barBtn);
                    frag.appendChild(barBtn);
                }
            });
            turnNavEl.appendChild(frag);
            const activeBtn = turnDotBtns.get(activeTurnIndex);
            if (activeBtn) {
                scrollTurnDotIntoRailView(activeBtn);
            }
        }

        function computeBestActiveTurnIndex() {
            if (!turnContainers.length) return -1;
            const scroller = getChatScroller();
            const scrollerRect = scroller
                ? scroller.getBoundingClientRect()
                : { top: 0, height: window.innerHeight };

            if (scroller && scroller.scrollHeight - scroller.clientHeight > 40
                && scroller.scrollTop + scroller.clientHeight >= scroller.scrollHeight - 24) {
                return turnContainers.length - 1;
            }

            const anchorY = scrollerRect.top + Math.min(220, scrollerRect.height * 0.28);
            let lo = 0;
            let hi = turnContainers.length - 1;
            let best = 0;
            while (lo <= hi) {
                const mid = (lo + hi) >> 1;
                const top = turnContainers[mid].getBoundingClientRect().top;
                if (top <= anchorY) {
                    best = mid;
                    lo = mid + 1;
                } else {
                    hi = mid - 1;
                }
            }
            return best;
        }

        function setActiveTurnDot(nextIndex) {
            if (nextIndex === activeTurnIndex) return;
            const nextGroup = findGroupIndex(turnGroups, nextIndex);
            if (nextGroup !== activeGroupIndex) {
                activeTurnIndex = nextIndex;
                activeGroupIndex = nextGroup;
                hideTurnCardNow();
                renderTurnRail();
                return;
            }
            const prevBtn = turnDotBtns.get(activeTurnIndex);
            if (prevBtn) prevBtn.classList.remove('is-active');
            activeTurnIndex = nextIndex;
            const nextBtn = turnDotBtns.get(activeTurnIndex);
            if (nextBtn) {
                nextBtn.classList.add('is-active');
                scrollTurnDotIntoRailView(nextBtn);
            }
        }

        function releaseJumpLock() {
            isJumpLocked = false;
            jumpTargetNode = null;
            if (jumpIdleTimer) {
                clearTimeout(jumpIdleTimer);
                jumpIdleTimer = null;
            }
            if (jumpMaxTimer) {
                clearTimeout(jumpMaxTimer);
                jumpMaxTimer = null;
            }
            while (jumpCleanupFns.length) {
                const fn = jumpCleanupFns.pop();
                try { fn(); } catch (_) { }
            }
        }

        function resetJumpIdleTimer(delay = 180) {
            if (jumpIdleTimer) {
                clearTimeout(jumpIdleTimer);
                jumpIdleTimer = null;
            }
            if (!isJumpLocked) return;
            jumpIdleTimer = setTimeout(() => {
                jumpIdleTimer = null;
                releaseJumpLock();
            }, delay);
        }

        function lockJumpUntilScrollEnd(scroller, targetNode) {
            releaseJumpLock();
            isJumpLocked = true;
            jumpTargetNode = targetNode || null;

            const scrollTarget = scroller || window;
            const onScrollEnd = () => {
                releaseJumpLock();
            };
            const onUserInterrupt = () => {
                releaseJumpLock();
                updateActiveTurnFromScroll();
            };
            const onUserKeyInterrupt = (e) => {
                if (!e.isTrusted) return;
                if (['ArrowUp', 'ArrowDown', 'PageUp', 'PageDown', 'Home', 'End', ' '].includes(e.key)) {
                    const activeEl = document.activeElement;
                    const inEditor = activeEl && (activeEl.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(activeEl.tagName));
                    if (!inEditor) {
                        releaseJumpLock();
                    }
                }
            };

            scrollTarget.addEventListener('scrollend', onScrollEnd, { passive: true });
            window.addEventListener('wheel', onUserInterrupt, { passive: true });
            window.addEventListener('touchstart', onUserInterrupt, { passive: true });
            window.addEventListener('keydown', onUserKeyInterrupt, { passive: true });
            if (scroller) {
                scroller.addEventListener('pointerdown', onUserInterrupt, { passive: true });
            }

            jumpCleanupFns.push(
                () => scrollTarget.removeEventListener('scrollend', onScrollEnd),
                () => window.removeEventListener('wheel', onUserInterrupt),
                () => window.removeEventListener('touchstart', onUserInterrupt),
                () => window.removeEventListener('keydown', onUserKeyInterrupt),
                () => {
                    if (scroller) scroller.removeEventListener('pointerdown', onUserInterrupt);
                }
            );

            resetJumpIdleTimer(320);
            jumpMaxTimer = setTimeout(() => {
                jumpMaxTimer = null;
                releaseJumpLock();
            }, 4000);
        }

        function updateActiveTurnFromScroll() {
            if (!turnContainers.length || isJumpLocked) return;
            setActiveTurnDot(computeBestActiveTurnIndex());
        }

        function jumpToTurn(index) {
            const target = turnContainers[index];
            if (!target) return;
            hideTurnCardNow();
            const scroller = getChatScroller();
            lockJumpUntilScrollEnd(scroller, target);
            setActiveTurnDot(index);
            if (scroller) {
                const sRect = scroller.getBoundingClientRect();
                const tRect = target.getBoundingClientRect();
                const nextTop = Math.max(0, scroller.scrollTop + (tRect.top - sRect.top) - 24);
                scroller.scrollTo({ top: nextTop, behavior: 'smooth' });
            } else {
                target.scrollIntoView({ behavior: 'smooth', block: 'start' });
            }
        }

        const SIDE_NAV_SELECTOR = '[data-test-id="side-nav"], side-navigation-content, bard-sidenav';

        function getSideNavEl() {
            return document.querySelector(SIDE_NAV_SELECTOR);
        }

        // 取侧边栏可见右边界作为聊天区真实左边界（新版 scroller 可能全宽，侧栏浮在上方或靠 padding 让位）
        function getVisibleSidebarRight(sideEl) {
            const side = sideEl || getSideNavEl();
            if (!side) return 0;
            const r = side.getBoundingClientRect();
            if (r.width <= 0 || r.right <= 0 || r.left >= window.innerWidth * 0.5) return 0;
            // 兜底：排除包住整页的全宽包装节点（非真实侧栏）
            if (r.width >= window.innerWidth * 0.5) return 0;
            const cs = window.getComputedStyle(side);
            if (cs.display === 'none' || cs.visibility === 'hidden' || cs.opacity === '0') return 0;
            return r.right;
        }

        const onSideNavTransitionEnd = () => {
            updateTurnNavPosition();
        };

        // 侧边栏宽度变化（ResizeObserver）或 transform 滑入滑出（transitionend）时同步导航条位置
        function ensureSideNavBinding(sideEl) {
            const side = sideEl === undefined ? getSideNavEl() : sideEl;
            if (side === boundSideForNav) return;
            if (boundSideForNav) {
                boundSideForNav.removeEventListener('transitionend', onSideNavTransitionEnd);
                if (turnResizeObserver) {
                    try { turnResizeObserver.unobserve(boundSideForNav); } catch (_) { }
                }
            }
            boundSideForNav = side;
            if (side) {
                if (turnResizeObserver) turnResizeObserver.observe(side);
                side.addEventListener('transitionend', onSideNavTransitionEnd, { passive: true });
            }
        }

        function unbindSideNavForNav() {
            if (boundSideForNav) {
                boundSideForNav.removeEventListener('transitionend', onSideNavTransitionEnd);
                boundSideForNav = null;
            }
        }

        function updateTurnNavPosition() {
            if (!turnNavEl.classList.contains('is-visible')) return;
            const scroller = getChatScroller();
            if (!scroller) return;
            const isRight = activeConfig.turnNavPosition === 'right';
            // 先集中读完几何信息，再统一写样式，避免读写交错触发强制同步布局
            const sRect = scroller.getBoundingClientRect();
            const firstTurn = turnContainers[0];
            const turnRect = firstTurn ? firstTurn.getBoundingClientRect() : null;
            const navWidth = 28;
            // 顺手刷新侧栏绑定（SPA 重建侧栏后仍能监听其宽度/滑出动画）
            const sideEl = getSideNavEl();
            ensureSideNavBinding(sideEl);
            // 左侧定位时取滚动容器左边界与侧栏右边界中的较大者，避免导航条与侧栏重叠
            const sideRight = isRight ? 0 : getVisibleSidebarRight(sideEl);
            const visibleLeft = Math.max(sRect.left, sideRight);

            let compact;
            let left;
            if (isRight) {
                // 按 clientWidth 计算滚动条内侧右边界，避开原生滚动条拖拽区
                const innerRight = sRect.left + (scroller.clientWidth || sRect.width);
                const firstRight = turnRect ? turnRect.right : innerRight - 80;
                const gap = innerRight - firstRight;
                compact = gap < 52;
                left = Math.max(8, Math.round(innerRight - navWidth - (compact ? 6 : 16)));
            } else {
                const firstLeft = turnRect ? turnRect.left : visibleLeft + 80;
                const gap = firstLeft - visibleLeft;
                compact = gap < 52;
                left = Math.max(8, Math.round(visibleLeft + (compact ? 6 : 16)));
            }

            if (compact !== lastNavCompact) {
                lastNavCompact = compact;
                turnNavEl.classList.toggle('is-compact', compact);
            }
            if (isRight !== lastNavRight) {
                lastNavRight = isRight;
                turnNavEl.classList.toggle('is-right', isRight);
                turnCardEl.classList.toggle('is-right', isRight);
            }
            const leftStr = `${left}px`;
            if (leftStr !== lastNavLeft) {
                lastNavLeft = leftStr;
                turnNavEl.style.left = leftStr;
            }
        }

        function updateBackToTopVisibility() {
            const scroller = getChatScroller();
            const scrollTop = scroller ? scroller.scrollTop : 0;
            const shouldShow = Boolean(
                activeConfig.backToTopEnabled
                && !isNewChatUrl()
                && scroller
                && scrollTop >= BACK_TO_TOP_THRESHOLD
            );
            if (shouldShow === lastBackToTopVisible) return;
            lastBackToTopVisible = shouldShow;
            backToTopBtn.classList.toggle('is-visible', shouldShow);
        }

        const onChatScroll = () => {
            if (isJumpLocked) resetJumpIdleTimer(180);
            if (scrollThrottleTimer) return;
            scrollThrottleTimer = setTimeout(() => {
                scrollThrottleTimer = null;
                updateBackToTopVisibility();
                // 仅当触底时由低频兜底高亮最后一轮
                if (!isJumpLocked && turnContainers.length >= 2 && boundChatScroller) {
                    const s = boundChatScroller;
                    if (s.scrollHeight - s.clientHeight > 40 && s.scrollTop + s.clientHeight >= s.scrollHeight - 24) {
                        setActiveTurnDot(turnContainers.length - 1);
                    }
                }
            }, 200);
        };

        const onWindowResize = () => {
            cachedWinW = window.innerWidth;
            cachedWinH = window.innerHeight;
            updateBackToTopVisibility();
            updateTurnNavPosition();
            updateActiveTurnFromScroll();
            if (isModalOpen) {
                const clamped = clampModalOffset(modalOffsetX, modalOffsetY);
                setModalOffset(clamped.x, clamped.y);
            }
        };

        function ensureScrollerBinding() {
            // 已绑定的容器若根本滚不动（页面刚加载时误绑到外层假容器），允许重新探测真正的滚动容器
            const scrollerStale = !boundChatScroller
                || !boundChatScroller.isConnected
                || boundChatScroller.scrollHeight <= boundChatScroller.clientHeight + 20;
            const scroller = getChatScroller(scrollerStale);
            if (scroller === boundChatScroller) return;
            if (boundChatScroller) {
                boundChatScroller.removeEventListener('scroll', onChatScroll);
            }
            if (turnResizeObserver) {
                turnResizeObserver.disconnect();
                turnResizeObserver = null;
            }
            // 切换滚动容器时重建 IntersectionObserver
            if (turnIO) {
                turnIO.disconnect();
                turnIO = null;
            }
            visibleTurnSet.clear();
            observedTurnSet = new WeakSet();
            boundChatScroller = scroller;
            if (boundChatScroller) {
                boundChatScroller.addEventListener('scroll', onChatScroll, { passive: true });
                if (typeof ResizeObserver === 'function') {
                    turnResizeObserver = new ResizeObserver(() => {
                        updateTurnNavPosition();
                    });
                    turnResizeObserver.observe(boundChatScroller);
                    if (boundSideForNav && boundSideForNav.isConnected) {
                        turnResizeObserver.observe(boundSideForNav);
                    }
                }
                ensureSideNavBinding();
                if (typeof IntersectionObserver === 'function') {
                    turnIO = new IntersectionObserver((entries) => {
                        for (const entry of entries) {
                            if (entry.isIntersecting) visibleTurnSet.add(entry.target);
                            else visibleTurnSet.delete(entry.target);
                        }
                        if (isJumpLocked || !turnContainers.length) return;
                        let bestIdx = -1;
                        visibleTurnSet.forEach((node) => {
                            const idx = turnIndexMap.get(node);
                            if (idx !== undefined && (bestIdx === -1 || idx < bestIdx)) bestIdx = idx;
                        });
                        if (bestIdx >= 0) setActiveTurnDot(bestIdx);
                    }, {
                        root: boundChatScroller,
                        rootMargin: '-18% 0px -70% 0px',
                        threshold: 0,
                    });
                    // 重建 IO 后立刻补挂当前轮次（避免旧轮次留在旧 observedTurnSet 里漏观测）
                    for (const node of turnContainers) {
                        if (!node || !node.isConnected) continue;
                        if (!observedTurnSet.has(node)) {
                            observedTurnSet.add(node);
                            turnIO.observe(node);
                        }
                    }
                }
                // 切换滚动容器后立刻刷新回到顶部按钮与导航条位置
                updateBackToTopVisibility();
                updateTurnNavPosition();
            }
        }

        function syncTurnNav() {
            const nextNavAria = t('turnNavEnable');
            if (turnNavEl.getAttribute('aria-label') !== nextNavAria) {
                turnNavEl.setAttribute('aria-label', nextNavAria);
            }
            const nextBttAria = t('backToTopTitle');
            if (backToTopBtn.getAttribute('aria-label') !== nextBttAria) {
                backToTopBtn.setAttribute('aria-label', nextBttAria);
            }

            if (isNewChatUrl() || (!activeConfig.turnNavEnabled && !activeConfig.backToTopEnabled && !activeConfig.longChatOptEnabled)) {
                turnContainers = [];
                turnGroups = [];
                activeGroupIndex = -1;
                lastTurnSignature = '';
                activeTurnIndex = -1;
                hideTurnCardNow();
                turnNavEl.classList.remove('is-visible');
                backToTopBtn.classList.remove('is-visible');
                lastBackToTopVisible = false;
                return;
            }

            ensureScrollerBinding();
            ensureSideNavBinding();
            updateBackToTopVisibility();

            const nodes = getTurnContainers();
            // 关闭导航条时仍执行长对话渲染优化（含单轮超长代码框）
            if (nodes.length) syncLongChatRenderOpt(nodes);
            // 轮次列表根容器就绪后挂浅层观察器（subtree: false）
            if (typeof attachTurnListObserver === 'function') attachTurnListObserver();

            if (!activeConfig.turnNavEnabled) {
                turnContainers = [];
                turnGroups = [];
                activeGroupIndex = -1;
                lastTurnSignature = '';
                activeTurnIndex = -1;
                hideTurnCardNow();
                turnNavEl.classList.remove('is-visible');
                return;
            }

            // 识别当前会话中新发送的轮次，在没有接口时间戳时补记本地发送时刻
            const currPath = window.location.pathname || '';
            const pathChanged = currPath !== seenTurnPath;
            if (pathChanged) {
                releaseJumpLock();
                seenTurnPath = currPath;
                seenTurnIds = new Set();
                seenTurnCount = 0;
                if (lastStreamSentAt && Date.now() - lastStreamSentAt < 60000 && nodes.length === 1) {
                    const id0 = getTurnId(nodes[0]);
                    if (id0 && !turnTimestamps.has(id0)) {
                        turnTimestamps.set(id0, lastStreamSentAt);
                    } else if (!id0) {
                        turnLocalTimestamps.set(nodes[0], lastStreamSentAt);
                    }
                }
                for (const n of nodes) {
                    const id = getTurnId(n);
                    if (id) seenTurnIds.add(id);
                }
                seenTurnCount = nodes.length;
            } else if (nodes.length) {
                const tail = nodes[nodes.length - 1];
                const tailId = getTurnId(tail, true);
                const tailSeen = tailId ? seenTurnIds.has(tailId) : seenTurnCount >= nodes.length;
                if (seenTurnCount > 0 && !tailSeen && !getTurnTimestampMs(tail)) {
                    const fallbackMs = (lastStreamSentAt && Date.now() - lastStreamSentAt < 60000)
                        ? lastStreamSentAt
                        : Date.now();
                    if (tailId) turnTimestamps.set(tailId, fallbackMs);
                    else turnLocalTimestamps.set(tail, fallbackMs);
                }
                for (const n of nodes) {
                    const id = getTurnId(n);
                    if (id) seenTurnIds.add(id);
                }
                seenTurnCount = nodes.length;
            }

            if (nodes.length < 2) {
                // 只有 1 轮时不保留导航容器，避免滚屏逻辑做无用功
                turnContainers = [];
                turnGroups = [];
                activeGroupIndex = -1;
                lastTurnSignature = '';
                activeTurnIndex = -1;
                hideTurnCardNow();
                turnNavEl.classList.remove('is-visible');
                return;
            }

            turnContainers = nodes;
            for (let i = 0; i < nodes.length; i++) {
                turnIndexMap.set(nodes[i], i);
                if (turnIO && !observedTurnSet.has(nodes[i])) {
                    observedTurnSet.add(nodes[i]);
                    turnIO.observe(nodes[i]);
                }
            }
            if (visibleTurnSet.size) {
                visibleTurnSet.forEach((node) => {
                    if (!node.isConnected) visibleTurnSet.delete(node);
                });
            }
            const nextGroups = computeTurnGroups(nodes);
            const groupSig = nextGroups.map((g) => `${g.start}-${g.end}`).join(',');
            const sig = `${nodes.length}|${nodes.map((n) => getTurnId(n) || '').join(',')}|${groupSig}|${detectPageLanguage()}`;

            let nextActiveIdx = -1;
            if (isJumpLocked && !pathChanged) {
                const mappedIdx = jumpTargetNode ? nodes.indexOf(jumpTargetNode) : -1;
                if (mappedIdx >= 0) {
                    nextActiveIdx = mappedIdx;
                } else if (activeTurnIndex >= 0 && activeTurnIndex < nodes.length) {
                    nextActiveIdx = activeTurnIndex;
                }
            }
            if (nextActiveIdx < 0) {
                nextActiveIdx = computeBestActiveTurnIndex();
            }
            const nextActiveGroup = findGroupIndex(nextGroups, nextActiveIdx);

            if (sig !== lastTurnSignature || nextActiveGroup !== activeGroupIndex) {
                lastTurnSignature = sig;
                turnGroups = nextGroups;
                activeGroupIndex = nextActiveGroup;
                activeTurnIndex = nextActiveIdx;
                hideTurnCardNow();
                renderTurnRail();
            } else {
                setActiveTurnDot(nextActiveIdx);
            }

            const wasVisible = turnNavEl.classList.contains('is-visible');
            turnNavEl.classList.add('is-visible');
            // 仅在从隐藏变可见（或导航方位变更）时定位一次，其余交给 ResizeObserver / resize
            if (!wasVisible || lastNavRight !== (activeConfig.turnNavPosition === 'right')) {
                updateTurnNavPosition();
            }
        }

        turnCardEl.addEventListener('mouseenter', () => {
            isTurnCardHovered = true;
            clearTurnCardHideTimer();
        });
        turnCardEl.addEventListener('mouseleave', () => {
            isTurnCardHovered = false;
            scheduleTurnCardHide();
        });
        turnCardEl.addEventListener('click', () => {
            if (previewTurnIndex >= 0 && previewGroupIndex < 0) {
                jumpToTurn(previewTurnIndex);
            }
        });
        window.addEventListener('resize', onWindowResize, { passive: true });

        scheduleTurnNavSync = (delay = 160) => {
            if (turnNavSyncTimer) return;
            turnNavSyncTimer = setTimeout(() => {
                turnNavSyncTimer = null;
                syncTurnNav();
            }, delay);
        };
        refreshTurnNavNow = () => {
            if (turnNavSyncTimer) {
                clearTimeout(turnNavSyncTimer);
                turnNavSyncTimer = null;
            }
            syncTurnNav();
        };
        // 路由切换后清空滚动相关脏缓存，确保新会话的回到顶部按钮与导航条位置立刻同步
        resetNavScrollState = () => {
            lastBackToTopVisible = null;
            lastNavLeft = '';
        };

        // 侧栏节点被 SPA 整体替换后重新绑定（仅在导航条可见且旧绑定失效时才查询 DOM）
        maybeRebindSideNav = () => {
            if (!turnNavEl.classList.contains('is-visible')) return;
            if (boundSideForNav && boundSideForNav.isConnected) return;
            const side = getSideNavEl();
            if (!side || side === boundSideForNav) return;
            ensureSideNavBinding(side);
            updateTurnNavPosition();
        };

        resetTurnNavPosition = () => {
            // 内容宽度/左右位置变化后清掉脏缓存并立即重算一次定位（必要时切紧凑贴边模式）
            lastNavLeft = '';
            lastNavCompact = null;
            lastNavRight = null;
            ensureSideNavBinding();
            updateTurnNavPosition();
        };
        onTurnTimestampsUpdated = () => {
            if (turnContainers.length > TURN_FOLD_THRESHOLD && typeof scheduleTurnNavSync === 'function') {
                scheduleTurnNavSync(80);
            }
            if (!turnCardEl.classList.contains('is-visible')) return;
            if (previewTurnIndex >= 0) {
                const tsMs = getTurnTimestampMs(turnContainers[previewTurnIndex]);
                turnCardTimeEl.textContent = tsMs ? formatTurnTime(tsMs) : '';
            } else if (previewGroupIndex >= 0) {
                renderTurnGroupCardContent(previewGroupIndex);
            }
        };

        onModelCapabilitiesUpdated = () => {
            if (isModalOpen && activeTab === 'model') {
                renderTabContent();
            }
        };

        teardownTurnNav = () => {
            stopModalDrag();
            hideTooltip();
            onTurnTimestampsUpdated = null;
            onModelCapabilitiesUpdated = null;
            if (turnNavSyncTimer) {
                clearTimeout(turnNavSyncTimer);
                turnNavSyncTimer = null;
            }
            clearTurnCardHideTimer();
            releaseJumpLock();
            if (scrollThrottleTimer) {
                clearTimeout(scrollThrottleTimer);
                scrollThrottleTimer = null;
            }
            if (turnIO) {
                turnIO.disconnect();
                turnIO = null;
            }
            visibleTurnSet.clear();
            observedTurnSet = new WeakSet();
            unbindSideNavForNav();
            if (boundChatScroller) {
                boundChatScroller.removeEventListener('scroll', onChatScroll);
                boundChatScroller = null;
            }
            if (turnResizeObserver) {
                turnResizeObserver.disconnect();
                turnResizeObserver = null;
            }
            window.removeEventListener('resize', onWindowResize);
            scheduleTurnNavSync = null;
            refreshTurnNavNow = null;
            resetTurnNavPosition = null;
            resetNavScrollState = null;
            maybeRebindSideNav = null;
        };

        // 侧边栏置顶浮层
        const NATIVE_PIN_MENU_SELECTOR = '.conversation-actions-menu, [role="menu"].mat-mdc-menu-panel';
        const pinPopInputEl = h('input', {
            class: 'ge-pin-pop-input',
            type: 'text',
            placeholder: t('pinSearchPlaceholder'),
            autocomplete: 'off',
            spellcheck: false,
        });
        const pinPopCountEl = h('span', { class: 'ge-pin-pop-count' });
        const pinPopClearBtn = h('button', {
            class: 'ge-pin-pop-clear',
            type: 'button',
            'aria-label': t('pinClearSearch'),
            onClick: () => {
                pinPopInputEl.value = '';
                renderPinPopoverList(true);
                pinPopInputEl.focus();
            },
        }, [ICONS.close(11)]);
        const pinPopListEl = h('div', { class: 'ge-pin-pop-list' });
        const pinPopEl = h('div', { class: 'ge-pin-pop', role: 'dialog', 'aria-label': t('pinGroupTitle') }, [
            h('div', { class: 'ge-pin-pop-search' }, [
                h('span', { class: 'ge-pin-pop-search-icon' }, [ICONS.search(13)]),
                pinPopInputEl,
                pinPopCountEl,
                pinPopClearBtn,
            ]),
            pinPopListEl,
        ]);

        let pinPopOpenTimer = null;
        let pinPopCloseTimer = null;
        let isPinPopOpen = false;
        let isPinPopHovered = false;
        let isPinPopSearchFocused = false;
        let isPinNativeMenuOpen = false;
        let keepPinPopAfterMenu = false;
        let pinMenuObserver = null;
        let pinMenuTimers = [];
        let pinMenuKeydownHandler = null;
        let activePinMenuRowEl = null;
        let activePinMenuSourceRowEl = null;
        let activePinMenuKey = null;
        let lastPinPopSnapshot = null;
        let pinPopAnchorEl = null;

        function getPinItemKey(item) {
            if (!item) return null;
            return item.href || item.row || null;
        }

        function findNativePinMenuButton(row) {
            if (!row) return null;
            const direct = row.querySelector(
                'button[data-test-id="actions-menu-button"], button[aria-haspopup="menu"], button[aria-haspopup="true"], [role="button"][aria-haspopup="menu"], .mat-mdc-menu-trigger'
            );
            if (direct) return direct;
            const btns = row.querySelectorAll('button, [role="button"]');
            for (const btn of btns) {
                if (btn.closest('a')) continue;
                const aria = (btn.getAttribute('aria-label') || btn.getAttribute('title') || '').toLowerCase();
                if (/more|option|menu|action|更多|选项|操作|菜单/.test(aria)) return btn;
            }
            return null;
        }

        function isPointInRect(x, y, rect) {
            return !!rect && x >= rect.left && x <= rect.right && y >= rect.top && y <= rect.bottom;
        }

        function isPointInPinPopArea(x, y) {
            if (isPointInRect(x, y, pinPopEl.getBoundingClientRect())) return true;
            const toggleEl = document.getElementById(PIN_TOGGLE_ID);
            return toggleEl ? isPointInRect(x, y, toggleEl.getBoundingClientRect()) : false;
        }

        function clearPinMenuTimers() {
            if (pinMenuTimers.length) {
                pinMenuTimers.forEach((id) => clearTimeout(id));
                pinMenuTimers = [];
            }
        }

        function releasePinMenuSourceRow() {
            if (!activePinMenuSourceRowEl) return;
            activePinMenuSourceRowEl.removeAttribute('data-gemini-menu-anchor');
            activePinMenuSourceRowEl.style.removeProperty('left');
            activePinMenuSourceRowEl.style.removeProperty('top');
            activePinMenuSourceRowEl = null;
        }

        function stopPinMenuWatch() {
            clearPinMenuTimers();
            if (pinMenuKeydownHandler) {
                window.removeEventListener('keydown', pinMenuKeydownHandler, true);
                pinMenuKeydownHandler = null;
            }
            if (pinMenuObserver) {
                pinMenuObserver.disconnect();
                pinMenuObserver = null;
            }
            if (activePinMenuRowEl) {
                activePinMenuRowEl.classList.remove('is-menu-open');
                activePinMenuRowEl = null;
            }
            releasePinMenuSourceRow();
            activePinMenuKey = null;
            isPinNativeMenuOpen = false;
        }

        function clearInitialPinMenuFocus(menu) {
            if (!menu) return;
            const focused = menu.querySelectorAll(
                '.cdk-focused, .cdk-mouse-focused, .cdk-keyboard-focused, .cdk-program-focused, .mat-mdc-menu-item-highlighted, [role="menuitem"]:focus, button:focus'
            );
            focused.forEach((el) => {
                if (document.activeElement === el && typeof el.blur === 'function') {
                    el.blur();
                }
                el.classList.remove(
                    'cdk-focused',
                    'cdk-mouse-focused',
                    'cdk-keyboard-focused',
                    'cdk-program-focused',
                    'mat-mdc-menu-item-highlighted'
                );
            });
        }

        function getOpenNativePinMenu() {
            const overlay = document.querySelector('.cdk-overlay-container');
            if (overlay) {
                const cdkMenu = overlay.querySelector(NATIVE_PIN_MENU_SELECTOR) || overlay.querySelector('[role="menu"]');
                if (cdkMenu) return cdkMenu;
            }
            const menus = document.querySelectorAll('[role="menu"]');
            for (let i = menus.length - 1; i >= 0; i--) {
                const m = menus[i];
                if (isSelfNode(m)) continue;
                const rect = m.getBoundingClientRect();
                if (rect.width > 0 || rect.height > 0 || m.offsetWidth > 0 || m.offsetHeight > 0) {
                    return m;
                }
            }
            return null;
        }

        function positionNativePinMenuBox(anchorRect) {
            const menu = getOpenNativePinMenu();
            if (!menu) return null;

            const box = menu.closest('.cdk-overlay-connected-position-bounding-box');
            const pane = menu.closest('.cdk-overlay-pane');
            if (box && pane) {
                const paneRect = pane.getBoundingClientRect();
                const menuW = Math.round(paneRect.width) || 240;
                const menuH = Math.round(paneRect.height) || 200;

                let left = Math.round(anchorRect.right + 8);
                if (left + menuW > window.innerWidth - 12) {
                    left = Math.max(12, Math.round(anchorRect.left - menuW - 8));
                }
                const top = Math.min(
                    window.innerHeight - menuH - 12,
                    Math.max(12, Math.round(anchorRect.top - 4))
                );

                box.style.inset = `${top}px auto auto ${left}px`;
                box.style.width = `${Math.max(menuW, window.innerWidth - left)}px`;
                box.style.height = `${Math.max(menuH, window.innerHeight - top)}px`;
                box.style.alignItems = 'flex-start';
                box.style.justifyContent = 'flex-start';
                return menu;
            }

            // 新版 Gemini (React + Base UI)：菜单挂在 body 下的 Portal 中，外层由 [role="presentation"] Positioner 控制坐标
            const positioner = menu.closest('[role="presentation"]')
                || menu.closest('.cdk-overlay-popover')
                || menu.closest('[popover]')
                || menu;
            const posRect = positioner.getBoundingClientRect();
            const fallbackRect = menu.getBoundingClientRect();
            const menuW = Math.round(posRect.width || fallbackRect.width) || 240;
            const menuH = Math.round(posRect.height || fallbackRect.height) || 200;

            let left = Math.round(anchorRect.right + 8);
            if (left + menuW > window.innerWidth - 12) {
                left = Math.max(12, Math.round(anchorRect.left - menuW - 8));
            }
            const top = Math.min(
                window.innerHeight - menuH - 12,
                Math.max(12, Math.round(anchorRect.top - 4))
            );

            positioner.style.setProperty('position', 'fixed', 'important');
            positioner.style.setProperty('left', `${left}px`, 'important');
            positioner.style.setProperty('top', `${top}px`, 'important');
            positioner.style.setProperty('right', 'auto', 'important');
            positioner.style.setProperty('bottom', 'auto', 'important');
            positioner.style.setProperty('inset', `${top}px auto auto ${left}px`, 'important');
            positioner.style.setProperty('transform', 'none', 'important');
            return menu;
        }

        function openNativePinMenu(item, rowEl, moreBtn, openedByMouse = true) {
            const nativeBtn = findNativePinMenuButton(item && item.row);
            if (!nativeBtn) return;

            hideTooltip();
            clearPinPopTimers();
            stopPinMenuWatch();

            const anchorRect = moreBtn.getBoundingClientRect();
            isPinNativeMenuOpen = true;
            keepPinPopAfterMenu = false;
            activePinMenuKey = getPinItemKey(item);
            activePinMenuRowEl = rowEl;
            rowEl.classList.add('is-menu-open');

            // 原行被隐藏（display: none）时，Base UI / Floating UI 无法测量触发器坐标；
            // 临时以透明无裁切状态锚定到当前三点按钮附近，待菜单关闭后还原。
            const sourceRow = item && item.row;
            if (sourceRow && window.getComputedStyle(sourceRow).display === 'none') {
                activePinMenuSourceRowEl = sourceRow;
                sourceRow.setAttribute('data-gemini-menu-anchor', 'true');
                sourceRow.style.left = `${Math.max(8, Math.round(anchorRect.left))}px`;
                sourceRow.style.top = `${Math.max(8, Math.round(anchorRect.top))}px`;
            }

            const isAngularCdkTrigger = nativeBtn.classList.contains('mat-mdc-menu-trigger')
                || Boolean(nativeBtn.closest('conversations-list, mat-list-item'));

            let hadUserKeydown = false;
            const menuOpenedAt = Date.now();
            if (openedByMouse && isAngularCdkTrigger) {
                pinMenuKeydownHandler = () => {
                    hadUserKeydown = true;
                };
                window.addEventListener('keydown', pinMenuKeydownHandler, true);
            }

            // 原行隐藏时 Angular CDK / Base UI 会将菜单定位到 (0,0)，等面板挂载后对齐到浮层按钮旁；
            // 仅对旧版 Angular Material 在鼠标打开初期清除焦点高亮，避免 Base UI 因 blur() 触发 focusout 自动关闭。
            const syncMenu = () => {
                if (!isPinNativeMenuOpen) return;
                const menu = positionNativePinMenuBox(anchorRect);
                if (menu && isAngularCdkTrigger && openedByMouse && !hadUserKeydown && (Date.now() - menuOpenedAt < 260)) {
                    clearInitialPinMenuFocus(menu);
                }
            };

            const watchRoot = document.body || document.documentElement;
            let menuAppeared = Boolean(getOpenNativePinMenu());
            if (watchRoot) {
                pinMenuObserver = new MutationObserver(() => {
                    const menu = getOpenNativePinMenu();
                    if (menu) {
                        menuAppeared = true;
                        syncMenu();
                    } else if (menuAppeared) {
                        const shouldKeep = keepPinPopAfterMenu;
                        keepPinPopAfterMenu = false;
                        stopPinMenuWatch();
                        schedulePinRun(160);
                        if (shouldKeep) {
                            isPinPopHovered = true;
                        } else if (!isPinPopHovered && !isPinPopSearchFocused) {
                            pinPopoverApi.scheduleClose();
                        }
                    }
                });
                pinMenuObserver.observe(watchRoot, { childList: true, subtree: true });
            }

            // 推迟到当前点击事件冒泡结束后再触发原生菜单按钮，避免 Base UI 的 outside-press 监听把本次点击当成外部点击而立即关闭菜单
            pinMenuTimers.push(setTimeout(() => {
                if (!isPinNativeMenuOpen || !nativeBtn.isConnected) return;
                if (openedByMouse && isAngularCdkTrigger) {
                    // 模拟鼠标来源点击，避免 Angular Material 将原生 .click() 误判为键盘/程序打开而高亮首项；
                    // 注意不要传 view: window（油猴沙箱下的 window 是 Proxy，会导致 new MouseEvent 抛 TypeError）。
                    const mouseInit = {
                        bubbles: true,
                        cancelable: true,
                        button: 0,
                        buttons: 1,
                        detail: 1,
                        clientX: Math.round(anchorRect.left + anchorRect.width / 2),
                        clientY: Math.round(anchorRect.top + anchorRect.height / 2),
                    };
                    try {
                        nativeBtn.dispatchEvent(new MouseEvent('mousedown', mouseInit));
                        nativeBtn.dispatchEvent(new MouseEvent('mouseup', { ...mouseInit, buttons: 0 }));
                        nativeBtn.dispatchEvent(new MouseEvent('click', { ...mouseInit, buttons: 0 }));
                    } catch (_) {
                        nativeBtn.click();
                    }
                } else {
                    nativeBtn.click();
                }

                requestAnimationFrame(() => {
                    syncMenu();
                    requestAnimationFrame(syncMenu);
                });
                pinMenuTimers.push(setTimeout(syncMenu, 45));
                pinMenuTimers.push(setTimeout(syncMenu, 150));
            }, 0));

            // 兜底：若菜单最终未能挂载，自动清理状态避免行一直卡在 is-menu-open
            pinMenuTimers.push(setTimeout(() => {
                if (isPinNativeMenuOpen && !menuAppeared && !getOpenNativePinMenu()) {
                    stopPinMenuWatch();
                }
            }, 900));
        }

        function clearPinPopTimers() {
            if (pinPopOpenTimer) {
                clearTimeout(pinPopOpenTimer);
                pinPopOpenTimer = null;
            }
            if (pinPopCloseTimer) {
                clearTimeout(pinPopCloseTimer);
                pinPopCloseTimer = null;
            }
        }

        function scrollActivePinnedIntoView() {
            const activeEl = pinPopListEl.querySelector('.ge-pin-pop-item.is-active');
            if (!activeEl) {
                pinPopListEl.scrollTop = 0;
                return;
            }
            const targetTop = activeEl.offsetTop - Math.round((pinPopListEl.clientHeight - activeEl.offsetHeight) / 2);
            pinPopListEl.scrollTop = Math.max(0, targetTop);
        }

        function positionPinPopover(anchorEl) {
            const anchor = anchorEl || pinPopAnchorEl || document.getElementById(PIN_TOGGLE_ID);
            if (!anchor) return;
            const rect = anchor.getBoundingClientRect();
            const cardLeft = Math.min(window.innerWidth - 288, Math.max(12, Math.round(rect.right + 10)));
            pinPopEl.style.left = `${cardLeft}px`;
            const cardHeight = pinPopEl.offsetHeight || 380;
            const rawTop = Math.round(rect.top - 8);
            const clampedTop = Math.min(window.innerHeight - cardHeight - 16, Math.max(16, rawTop));
            pinPopEl.style.top = `${clampedTop}px`;
        }

        function renderPinPopoverList(scrollToActive = false, skipIfUnchanged = false) {
            const lang = uiLang();
            const kw = (pinPopInputEl.value || '').trim().toLowerCase();
            const total = pinnedEntries.length;
            const matched = kw
                ? pinnedEntries.filter((item) => item.title.toLowerCase().includes(kw))
                : pinnedEntries;
            const nextRows = matched.map((item) => ({
                item,
                hasNativeMenu: Boolean(findNativePinMenuButton(item.row)),
            }));

            if (skipIfUnchanged && lastPinPopSnapshot) {
                const prev = lastPinPopSnapshot;
                if (
                    prev.lang === lang
                    && prev.kw === kw
                    && prev.total === total
                    && prev.rows.length === nextRows.length
                    && prev.rows.every((p, idx) => {
                        const n = nextRows[idx];
                        return p.row === n.item.row
                            && p.link === n.item.link
                            && p.href === n.item.href
                            && p.title === n.item.title
                            && p.isActive === n.item.isActive
                            && p.hasNativeMenu === n.hasNativeMenu;
                    })
                ) {
                    return;
                }
            }

            lastPinPopSnapshot = {
                lang,
                kw,
                total,
                rows: nextRows.map(({ item, hasNativeMenu }) => ({
                    row: item.row,
                    link: item.link,
                    href: item.href,
                    title: item.title,
                    isActive: item.isActive,
                    hasNativeMenu,
                })),
            };

            hideTooltip();
            pinPopInputEl.placeholder = t('pinSearchPlaceholder');
            pinPopClearBtn.setAttribute('aria-label', t('pinClearSearch'));
            pinPopEl.setAttribute('aria-label', t('pinGroupTitle'));
            pinPopClearBtn.classList.toggle('is-show', kw.length > 0);

            pinPopCountEl.textContent = kw ? `${matched.length} / ${total}` : String(total);
            pinPopListEl.textContent = '';

            if (!matched.length) {
                pinPopListEl.appendChild(h('div', { class: 'ge-pin-pop-empty', text: t('pinSearchEmpty') }));
                return;
            }

            let nextActiveMenuRowEl = null;
            const frag = document.createDocumentFragment();
            for (const { item, hasNativeMenu } of nextRows) {
                const titleSpan = h('span', { class: 'ge-pin-pop-item-title', text: item.title });

                const mainBtn = h('button', {
                    class: 'ge-pin-pop-item-main',
                    type: 'button',
                    onMouseenter: () => {
                        if (isPinNativeMenuOpen) return;
                        // 仅当标题实际发生单行省略截断时才弹出完整标题 Tooltip
                        if (titleSpan.scrollWidth > titleSpan.clientWidth + 1) {
                            showTooltip(rowEl, item.title, {
                                placement: 'right',
                                variant: 'title',
                                delayMs: 240,
                                containerRect: pinPopEl.getBoundingClientRect(),
                            });
                        } else {
                            hideTooltip();
                        }
                    },
                    onMouseleave: () => hideTooltip(),
                    onClick: () => {
                        hideTooltip();
                        closePinPopoverNow();
                        if (item.link && item.link.isConnected) {
                            item.link.click();
                        } else if (item.href) {
                            window.location.href = item.href;
                        }
                        schedulePinRun(120);
                    },
                }, [
                    h('span', { class: 'ge-pin-pop-item-dot' }),
                    titleSpan,
                ]);

                const children = [mainBtn];
                let moreBtn = null;
                if (hasNativeMenu) {
                    moreBtn = h('button', {
                        class: 'ge-pin-pop-item-more',
                        type: 'button',
                        'aria-label': t('pinMoreAria'),
                        onMouseenter: () => hideTooltip(),
                        onClick: (e) => {
                            e.preventDefault();
                            e.stopPropagation();
                            openNativePinMenu(item, rowEl, moreBtn, e.detail > 0);
                        },
                    }, [ICONS.moreVert(15)]);
                    children.push(moreBtn);
                }

                const isMenuOpen = Boolean(
                    isPinNativeMenuOpen && activePinMenuKey && getPinItemKey(item) === activePinMenuKey
                );
                const rowEl = h('div', {
                    class: `ge-pin-pop-item${item.isActive ? ' is-active' : ''}${isMenuOpen ? ' is-menu-open' : ''}`,
                }, children);
                if (isMenuOpen) {
                    nextActiveMenuRowEl = rowEl;
                }
                frag.appendChild(rowEl);
            }
            if (isPinNativeMenuOpen) {
                activePinMenuRowEl = nextActiveMenuRowEl;
            }
            pinPopListEl.appendChild(frag);

            if (scrollToActive && !kw) {
                scrollActivePinnedIntoView();
            } else if (kw) {
                pinPopListEl.scrollTop = 0;
            }
        }

        function openPinPopoverNow(anchorEl) {
            if (activeConfig.pinDisplayMode !== 'popover' || !pinnedEntries.length) return;
            clearPinPopTimers();
            pinPopAnchorEl = anchorEl || document.getElementById(PIN_TOGGLE_ID);
            const wasOpen = isPinPopOpen;
            if (!wasOpen) {
                pinPopInputEl.value = '';
            }
            isPinPopOpen = true;
            renderPinPopoverList(false);
            pinPopEl.classList.add('is-visible');
            positionPinPopover(pinPopAnchorEl);
            if (!wasOpen) {
                // 打开时把当前置顶项滚到列表中间
                scrollActivePinnedIntoView();
            }
            refreshPinUI(lastPinnedCount);
        }

        function closePinPopoverNow() {
            clearPinPopTimers();
            stopPinMenuWatch();
            keepPinPopAfterMenu = false;
            lastPinPopSnapshot = null;
            hideTooltip();
            if (!isPinPopOpen) return;
            isPinPopOpen = false;
            isPinPopHovered = false;
            isPinPopSearchFocused = false;
            pinPopEl.classList.remove('is-visible');
            if (shadow.activeElement === pinPopInputEl) {
                pinPopInputEl.blur();
            }
            refreshPinUI(lastPinnedCount);
        }

        pinPopListEl.addEventListener('scroll', () => hideTooltip(), { passive: true });

        pinPopInputEl.addEventListener('input', () => {
            const kw = (pinPopInputEl.value || '').trim();
            renderPinPopoverList(!kw);
        });
        pinPopInputEl.addEventListener('focus', () => {
            isPinPopSearchFocused = true;
            clearPinPopTimers();
        });
        pinPopInputEl.addEventListener('blur', () => {
            isPinPopSearchFocused = false;
            if (!isPinPopHovered) {
                pinPopoverApi.scheduleClose();
            }
        });
        pinPopEl.addEventListener('mouseenter', () => {
            isPinPopHovered = true;
            clearPinPopTimers();
        });
        pinPopEl.addEventListener('mouseleave', () => {
            isPinPopHovered = false;
            if (!isPinPopSearchFocused) {
                pinPopoverApi.scheduleClose();
            }
        });

        const onPinPopDocMouseDown = (e) => {
            if (!isPinPopOpen || !e.isTrusted) return;
            const target = e.target;
            if (target === uiHost) return;
            if (target && typeof target.closest === 'function' && target.closest(`#${PIN_TOGGLE_ID}, .cdk-overlay-pane, .cdk-overlay-popover, [popover], [role="menu"]`)) return;
            const openMenu = isPinNativeMenuOpen ? getOpenNativePinMenu() : null;
            const openPos = openMenu ? (openMenu.closest('[role="presentation"]') || openMenu) : null;
            if (openPos && openPos.contains(target)) return;
            // 官方操作菜单打开时会铺设全屏透明遮罩，若点击坐标落在浮层卡片内，仅让官方菜单关闭，保留浮层卡片
            if (isPinNativeMenuOpen && isPointInPinPopArea(e.clientX, e.clientY)) {
                keepPinPopAfterMenu = true;
                isPinPopHovered = true;
                return;
            }
            closePinPopoverNow();
        };
        window.addEventListener('mousedown', onPinPopDocMouseDown, { passive: true, capture: true });

        pinPopoverApi = {
            scheduleOpen: (anchorEl) => {
                if (activeConfig.pinDisplayMode !== 'popover' || !pinnedEntries.length) return;
                if (pinPopCloseTimer) {
                    clearTimeout(pinPopCloseTimer);
                    pinPopCloseTimer = null;
                }
                if (isPinPopOpen) {
                    positionPinPopover(anchorEl);
                    return;
                }
                if (pinPopOpenTimer) clearTimeout(pinPopOpenTimer);
                const delay = activeConfig.pinPopoverDelayMs;
                if (delay <= 0) {
                    openPinPopoverNow(anchorEl);
                } else {
                    pinPopOpenTimer = setTimeout(() => {
                        pinPopOpenTimer = null;
                        openPinPopoverNow(anchorEl);
                    }, delay);
                }
            },
            scheduleClose: () => {
                if (pinPopOpenTimer) {
                    clearTimeout(pinPopOpenTimer);
                    pinPopOpenTimer = null;
                }
                if (!isPinPopOpen || isPinPopHovered || isPinPopSearchFocused || isPinNativeMenuOpen) return;
                if (pinPopCloseTimer) clearTimeout(pinPopCloseTimer);
                pinPopCloseTimer = setTimeout(() => {
                    pinPopCloseTimer = null;
                    if (!isPinPopHovered && !isPinPopSearchFocused && !isPinNativeMenuOpen) {
                        closePinPopoverNow();
                    }
                }, 180);
            },
            toggle: (anchorEl) => {
                if (isPinPopOpen) {
                    closePinPopoverNow();
                } else {
                    openPinPopoverNow(anchorEl);
                }
            },
            closeNow: closePinPopoverNow,
            hasNativeMenu: (row) => Boolean(findNativePinMenuButton(row)),
            openNativeMenu: (item, rowEl, moreBtn, openedByMouse = true) => {
                openNativePinMenu(item, rowEl, moreBtn, openedByMouse);
            },
            getActiveMenuKey: () => (isPinNativeMenuOpen ? activePinMenuKey : null),
            refreshIfOpen: () => {
                if (!isPinPopOpen) return;
                const prevScroll = pinPopListEl.scrollTop;
                renderPinPopoverList(false, true);
                positionPinPopover(pinPopAnchorEl);
                pinPopListEl.scrollTop = prevScroll;
            },
            isOpen: () => isPinPopOpen,
            isNativeMenuOpen: () => isPinNativeMenuOpen,
            teardown: () => {
                clearPinPopTimers();
                stopPinMenuWatch();
                window.removeEventListener('mousedown', onPinPopDocMouseDown, true);
                pinPopoverApi = null;
            },
        };

        // 输入框剩余额度圆环与详情卡片
        const USAGE_RING_R = 7.5;
        const USAGE_RING_CIRC = 2 * Math.PI * USAGE_RING_R;
        const openUsagePage = () => {
            window.open(`${window.location.origin}${getAccountUrlPrefix()}/usage`, '_blank', 'noopener');
        };
        const USAGE_PAGE_CSS = `
            #${USAGE_BTN_ID} {
                width: 32px !important;
                height: 32px !important;
                border-radius: 9999px !important;
                border: none !important;
                background: transparent !important;
                padding: 0 !important;
                margin: 0 -4px 0 14px !important;
                display: inline-flex !important;
                align-items: center !important;
                justify-content: center !important;
                align-self: center !important;
                cursor: pointer !important;
                flex-shrink: 0 !important;
                outline: none !important;
                transition: background 0.16s ease !important;
            }
            #${USAGE_BTN_ID}.is-new-ui {
                margin: 0 2px 0 4px !important;
            }
            #${USAGE_BTN_ID}:hover,
            #${USAGE_BTN_ID}.is-open {
                background: rgba(255, 255, 255, 0.08) !important;
            }
            body:not(.dark-theme) #${USAGE_BTN_ID}:hover,
            body:not(.dark-theme) #${USAGE_BTN_ID}.is-open {
                background: rgba(0, 0, 0, 0.06) !important;
            }
        `;

        function createQuotaRingSvg(size = 18) {
            const svg = document.createElementNS(SVG_NS, 'svg');
            svg.setAttribute('width', String(size));
            svg.setAttribute('height', String(size));
            svg.setAttribute('viewBox', '0 0 20 20');
            svg.setAttribute('aria-hidden', 'true');
            svg.style.display = 'block';

            const track = document.createElementNS(SVG_NS, 'circle');
            track.setAttribute('cx', '10');
            track.setAttribute('cy', '10');
            track.setAttribute('r', String(USAGE_RING_R));
            track.setAttribute('fill', 'none');
            track.setAttribute('stroke-width', '2.2');

            const prog = document.createElementNS(SVG_NS, 'circle');
            prog.setAttribute('cx', '10');
            prog.setAttribute('cy', '10');
            prog.setAttribute('r', String(USAGE_RING_R));
            prog.setAttribute('fill', 'none');
            prog.setAttribute('stroke-width', '2.2');
            prog.setAttribute('stroke-linecap', 'round');
            prog.setAttribute('stroke-dasharray', USAGE_RING_CIRC.toFixed(3));
            prog.setAttribute('stroke-dashoffset', USAGE_RING_CIRC.toFixed(3));
            prog.setAttribute('transform', 'rotate(-90 10 10)');
            prog.style.transition = 'stroke-dashoffset 0.28s ease, stroke 0.2s ease';

            svg.appendChild(track);
            svg.appendChild(prog);
            return { svg, track, prog };
        }

        function getQuotaColor(leftPct, dark) {
            if (!Number.isFinite(leftPct)) return dark ? 'rgba(255,255,255,0.28)' : 'rgba(0,0,0,0.24)';
            if (leftPct <= 10) return dark ? '#f28b82' : '#d93025';
            if (leftPct <= 25) return dark ? '#fdd663' : '#e37400';
            return dark ? '#81c995' : '#1e8e3e';
        }

        function updateQuotaRingVisual(ringObj, leftPct) {
            const dark = isDarkTheme();
            ringObj.track.setAttribute('stroke', dark ? 'rgba(255, 255, 255, 0.16)' : 'rgba(0, 0, 0, 0.13)');
            if (!Number.isFinite(leftPct)) {
                ringObj.prog.setAttribute('stroke', 'transparent');
                ringObj.prog.setAttribute('stroke-dashoffset', USAGE_RING_CIRC.toFixed(3));
                return;
            }
            const clamped = Math.min(100, Math.max(0, leftPct));
            const offset = USAGE_RING_CIRC * (1 - clamped / 100);
            ringObj.prog.setAttribute('stroke', getQuotaColor(clamped, dark));
            ringObj.prog.setAttribute('stroke-dashoffset', offset.toFixed(3));
        }

        function pickRingPool(data) {
            if (!data) return null;
            const h5 = data.fiveHourly;
            const wk = data.weekly;
            if (!h5 && !wk) return null;
            if (activeConfig.usageRingMetric === 'weekly') return wk || h5;
            if (activeConfig.usageRingMetric === 'min') {
                if (h5 && wk) return h5.leftPct <= wk.leftPct ? h5 : wk;
                return h5 || wk;
            }
            return h5 || wk;
        }

        function formatTierLabel(tier) {
            if (tier === 'TIER1') return 'PRO';
            if (tier === 'TIER2') return 'ULTRA';
            return '';
        }

        const usageTitleEl = h('span', { class: 'ge-usage-title', text: t('usageCardTitle') });
        const usageTierEl = h('span', { class: 'ge-usage-tier' });
        const usageRefreshBtn = h('button', {
            class: 'ge-usage-icon-btn',
            type: 'button',
            title: t('usageRefreshTip'),
            'aria-label': t('usageRefreshTip'),
            onClick: (e) => {
                e.stopPropagation();
                fetchUsageInfo({ force: true, manual: true });
            },
        }, [ICONS.refresh(13)]);
        const usageOpenPageBtn = h('button', {
            class: 'ge-usage-icon-btn',
            type: 'button',
            title: t('usageOpenPageTip'),
            'aria-label': t('usageOpenPageTip'),
            onClick: (e) => {
                e.stopPropagation();
                openUsagePage();
            },
        }, [ICONS.externalLink(13)]);
        const usageBodyEl = h('div', { class: 'ge-usage-rows' });
        const usageFootEl = h('div', { class: 'ge-usage-foot' });

        const usagePopEl = h('div', {
            class: 'ge-usage-pop',
            role: 'dialog',
            'aria-label': t('usageCardTitle'),
        }, [
            h('div', { class: 'ge-usage-head' }, [
                h('div', { class: 'ge-usage-title-wrap' }, [usageTitleEl, usageTierEl]),
                h('div', { class: 'ge-usage-actions' }, [usageRefreshBtn, usageOpenPageBtn]),
            ]),
            usageBodyEl,
            usageFootEl,
        ]);

        const inputRingObj = createQuotaRingSvg(18);
        const usageRingBtn = h('button', {
            id: USAGE_BTN_ID,
            type: 'button',
            'aria-label': t('usageRingAria'),
        }, [inputRingObj.svg]);

        let isUsagePopOpen = false;
        let isUsageRingHovered = false;
        let isUsagePopHovered = false;
        let isRemountingUsageBtn = false;
        let usagePopOpenTimer = null;
        let usagePopCloseTimer = null;
        let usageInitialFetchTimer = null;

        function isUsageHoveredNow() {
            if (isUsageRingHovered || isUsagePopHovered) return true;
            try {
                if (usageRingBtn.isConnected && usageRingBtn.matches(':hover')) return true;
                if (usagePopEl.matches(':hover')) return true;
            } catch (_) { }
            return false;
        }

        function clearUsagePopTimers() {
            if (usagePopOpenTimer) {
                clearTimeout(usagePopOpenTimer);
                usagePopOpenTimer = null;
            }
            if (usagePopCloseTimer) {
                clearTimeout(usagePopCloseTimer);
                usagePopCloseTimer = null;
            }
        }

        function positionUsagePopover() {
            if (!usageRingBtn.isConnected) return;
            const r = usageRingBtn.getBoundingClientRect();
            if (r.width === 0 && r.height === 0) return;
            const popWidth = usagePopEl.offsetWidth || 310;
            const popHeight = usagePopEl.offsetHeight || 168;
            const left = Math.min(
                window.innerWidth - popWidth - 16,
                Math.max(16, Math.round(r.right - popWidth + 24))
            );
            const top = Math.max(16, Math.round(r.top - popHeight - 10));
            usagePopEl.style.left = `${left}px`;
            usagePopEl.style.top = `${top}px`;
        }

        function renderUsageUI() {
            const lang = detectPageLanguage();
            const chosen = pickRingPool(usageData);
            updateQuotaRingVisual(inputRingObj, chosen ? chosen.leftPct : NaN);

            const ariaText = chosen
                ? `${t('usageRingAria', null, lang)} (${t('usageLeftPct', { pct: chosen.leftPct }, lang)})`
                : t('usageRingAria', null, lang);
            usageRingBtn.setAttribute('aria-label', ariaText);

            usageTitleEl.textContent = t('usageCardTitle', null, lang);
            usagePopEl.setAttribute('aria-label', t('usageCardTitle', null, lang));
            usageRefreshBtn.title = t('usageRefreshTip', null, lang);
            usageRefreshBtn.setAttribute('aria-label', t('usageRefreshTip', null, lang));
            usageOpenPageBtn.title = t('usageOpenPageTip', null, lang);
            usageOpenPageBtn.setAttribute('aria-label', t('usageOpenPageTip', null, lang));
            usageRefreshBtn.classList.toggle('is-spinning', usageStatus === 'loading');
            usageTierEl.textContent = usageData ? formatTierLabel(usageData.subscriptionTier) : '';

            usageBodyEl.textContent = '';
            usageFootEl.textContent = '';

            if (usageStatus === 'unavailable') {
                usageBodyEl.appendChild(h('div', { class: 'ge-usage-msg', text: t('usageUnavailable', null, lang) }));
            } else if (usageData && (usageData.fiveHourly || usageData.weekly)) {
                const buildRow = (labelKey, pool) => {
                    if (!pool) return null;
                    const rowRing = createQuotaRingSvg(18);
                    updateQuotaRingVisual(rowRing, pool.leftPct);
                    const resetText = formatUsageResetText(pool.refreshesAt, lang);
                    return h('div', { class: 'ge-usage-row' }, [
                        h('div', { class: 'ge-usage-row-left' }, [
                            h('div', { class: 'ge-usage-row-label', text: t(labelKey, null, lang) }),
                            resetText ? h('div', { class: 'ge-usage-row-reset', text: resetText }) : null,
                        ].filter(Boolean)),
                        h('div', { class: 'ge-usage-row-right' }, [
                            h('span', { class: 'ge-usage-pct', text: t('usageLeftPct', { pct: pool.leftPct }, lang) }),
                            rowRing.svg,
                        ]),
                    ]);
                };
                const r5 = buildRow('usage5hLabel', usageData.fiveHourly);
                const rw = buildRow('usageWeeklyLabel', usageData.weekly);
                if (r5) usageBodyEl.appendChild(r5);
                if (rw) usageBodyEl.appendChild(rw);
                if (usageData.fetchedAt) {
                    usageFootEl.textContent = formatUsageUpdatedText(usageData.fetchedAt, lang);
                }
            } else if (usageStatus === 'sync_needed') {
                usageBodyEl.appendChild(h('div', { class: 'ge-usage-msg', text: t('usageSyncNeeded', null, lang) }));
                usageBodyEl.appendChild(h('button', {
                    class: 'ge-usage-sync-btn',
                    type: 'button',
                    text: t('usageOpenSyncBtn', null, lang),
                    onClick: (e) => {
                        e.stopPropagation();
                        window.open(`${window.location.origin}${getAccountUrlPrefix()}/usage`, '_blank', 'noopener');
                    },
                }));
            } else {
                usageBodyEl.appendChild(h('div', { class: 'ge-usage-msg', text: t('usageLoading', null, lang) }));
            }

            if (isUsagePopOpen) {
                positionUsagePopover();
            }
        }

        function closeUsagePopoverNow() {
            clearUsagePopTimers();
            isUsagePopOpen = false;
            isUsageRingHovered = false;
            isUsagePopHovered = false;
            usagePopEl.classList.remove('is-visible');
            usageRingBtn.classList.remove('is-open');
        }

        function openUsagePopoverNow() {
            if (!activeConfig.usageWidgetEnabled || !usageRingBtn.isConnected) return;
            clearUsagePopTimers();
            if (pinPopoverApi && pinPopoverApi.isOpen()) pinPopoverApi.closeNow();
            hideTurnCardNow();

            isUsagePopOpen = true;
            usageRingBtn.classList.add('is-open');
            usagePopEl.classList.add('is-visible');
            // 若缓存已过期或窗口已过重置点，打开卡片时顺手静默拉取最新额度
            if (!isUsageCacheFresh(usageData)) {
                fetchUsageInfo({ force: false });
            }
            renderUsageUI();
            positionUsagePopover();
            requestAnimationFrame(() => {
                if (isUsagePopOpen) positionUsagePopover();
            });
        }

        function scheduleOpenUsagePopover() {
            if (!activeConfig.usageWidgetEnabled) return;
            if (usagePopCloseTimer) {
                clearTimeout(usagePopCloseTimer);
                usagePopCloseTimer = null;
            }
            if (isUsagePopOpen) {
                positionUsagePopover();
                return;
            }
            if (usagePopOpenTimer) clearTimeout(usagePopOpenTimer);
            usagePopOpenTimer = setTimeout(() => {
                usagePopOpenTimer = null;
                openUsagePopoverNow();
            }, 140);
        }

        function scheduleCloseUsagePopover() {
            if (usagePopOpenTimer) {
                clearTimeout(usagePopOpenTimer);
                usagePopOpenTimer = null;
            }
            if (!isUsagePopOpen || isUsageHoveredNow()) return;
            if (usagePopCloseTimer) clearTimeout(usagePopCloseTimer);
            usagePopCloseTimer = setTimeout(() => {
                usagePopCloseTimer = null;
                if (!isUsageHoveredNow()) {
                    closeUsagePopoverNow();
                }
            }, 180);
        }

        usageRingBtn.addEventListener('mouseenter', () => {
            isUsageRingHovered = true;
            scheduleOpenUsagePopover();
        });
        usageRingBtn.addEventListener('mouseleave', () => {
            if (isRemountingUsageBtn) return;
            isUsageRingHovered = false;
            scheduleCloseUsagePopover();
        });
        usageRingBtn.addEventListener('click', (e) => {
            e.preventDefault();
            e.stopPropagation();
            if (isUsagePopOpen) closeUsagePopoverNow();
            else openUsagePopoverNow();
        });
        usagePopEl.addEventListener('mouseenter', () => {
            isUsagePopHovered = true;
            if (usagePopCloseTimer) {
                clearTimeout(usagePopCloseTimer);
                usagePopCloseTimer = null;
            }
        });
        usagePopEl.addEventListener('mouseleave', () => {
            isUsagePopHovered = false;
            scheduleCloseUsagePopover();
        });

        const onUsageDocMouseDown = (e) => {
            if (!isUsagePopOpen) return;
            const target = e.target;
            if (target === uiHost) return;
            if (target && typeof target.closest === 'function' && target.closest(`#${USAGE_BTN_ID}`)) return;
            closeUsagePopoverNow();
        };
        window.addEventListener('mousedown', onUsageDocMouseDown, { passive: true, capture: true });

        function findUsageMountAnchor() {
            const trailing = document.querySelector('.trailing-actions-wrapper');
            if (trailing) {
                const modelPicker = trailing.querySelector('.model-picker-container');
                if (modelPicker) return { anchor: modelPicker, isNewUi: false };
            }
            const pickerBtn = getPickerButton();
            if (!pickerBtn) return null;
            let anchor = pickerBtn;
            while (
                anchor.parentElement
                && anchor.parentElement !== document.body
                && (
                    anchor.parentElement.children.length === 1
                    || window.getComputedStyle(anchor.parentElement).display === 'contents'
                )
            ) {
                anchor = anchor.parentElement;
            }
            return { anchor, isNewUi: true };
        }

        function syncUsageRingMount() {
            if (!activeConfig.usageWidgetEnabled || usageStatus === 'unavailable') {
                closeUsagePopoverNow();
                if (usageRingBtn.isConnected) usageRingBtn.remove();
                return;
            }

            // 已挂载在页面中且紧跟有效兄弟节点时直接返回
            if (usageRingBtn.isConnected && usageRingBtn.previousElementSibling) {
                return;
            }

            const found = findUsageMountAnchor();
            if (!found || !found.anchor) {
                if (isUsagePopOpen && !usageRingBtn.isConnected) closeUsagePopoverNow();
                return;
            }
            const { anchor, isNewUi } = found;
            usageRingBtn.classList.toggle('is-new-ui', isNewUi);

            const styleEl = getOrCreateStyle(USAGE_STYLE_ID);
            if (styleEl.textContent !== USAGE_PAGE_CSS) {
                styleEl.textContent = USAGE_PAGE_CSS;
            }

            isRemountingUsageBtn = true;
            try {
                anchor.insertAdjacentElement('afterend', usageRingBtn);
            } finally {
                isRemountingUsageBtn = false;
            }
            renderUsageUI();
        }

        onUsageStateUpdated = () => {
            syncUsageRingMount();
            renderUsageUI();
        };

        usageWidgetApi = {
            syncMount: syncUsageRingMount,
            isMounted: () => usageRingBtn.isConnected,
            containsNode: (node) => Boolean(node && (node === usageRingBtn || usageRingBtn.contains(node))),
            refreshTheme: () => renderUsageUI(),
            onConfigChange: () => {
                if (!activeConfig.usageWidgetEnabled) {
                    closeUsagePopoverNow();
                    if (usageRingBtn.isConnected) usageRingBtn.remove();
                    return;
                }
                syncUsageRingMount();
                renderUsageUI();
                if (!usageData) {
                    fetchUsageInfo({ force: false });
                }
            },
            closeNow: closeUsagePopoverNow,
            isOpen: () => isUsagePopOpen,
            teardown: () => {
                onUsageStateUpdated = null;
                clearUsagePopTimers();
                if (usageInitialFetchTimer) {
                    clearTimeout(usageInitialFetchTimer);
                    usageInitialFetchTimer = null;
                }
                window.removeEventListener('mousedown', onUsageDocMouseDown, true);
                if (usageRingBtn.isConnected) usageRingBtn.remove();
                const st = document.getElementById(USAGE_STYLE_ID);
                if (st) st.remove();
                usageWidgetApi = null;
            },
        };

        shadow.appendChild(turnNavEl);
        shadow.appendChild(turnCardEl);
        shadow.appendChild(pinPopEl);
        shadow.appendChild(usagePopEl);
        shadow.appendChild(backToTopBtn);
        shadow.appendChild(fabWrap);
        shadow.appendChild(tooltipEl);
        shadow.appendChild(backdropEl);
        shadow.appendChild(toastEl);
        scheduleTurnNavSync(200);

        // 先读本地缓存，过期则延迟 1.5s 再拉取
        if (activeConfig.usageWidgetEnabled) {
            const cachedUsage = readUsageCacheForAccount();
            if (cachedUsage) {
                usageData = cachedUsage;
                usageStatus = cachedUsage.canSeeUsageLimits === false ? 'unavailable' : 'ready';
                lastUsageFetchAt = cachedUsage.fetchedAt || 0;
            }
            syncUsageRingMount();
            renderUsageUI();
            if (!isUsageCacheFresh(cachedUsage)) {
                usageInitialFetchTimer = setTimeout(() => {
                    usageInitialFetchTimer = null;
                    if (activeConfig.usageWidgetEnabled) {
                        fetchUsageInfo({ force: false });
                    }
                }, 1500);
            }
        }
    }

    // 局部观察器与挂载节流状态
    let turnListObserver = null;
    let boundTurnListRoot = null;
    let sidebarObserver = null;
    let boundSidebarRoot = null;
    let usageMountTimer = null;

    function isSelfNode(target) {
        if (!target) return true;
        if (target === uiHost || (uiHost && uiHost.contains(target))) return true;
        if (pinToggleBtnEl && (target === pinToggleBtnEl || pinToggleBtnEl.contains(target))) return true;
        if (pinSectionEl && (target === pinSectionEl || pinSectionEl.contains(target))) return true;
        if (usageWidgetApi && usageWidgetApi.containsNode(target)) return true;
        if (target.id === PIN_TOGGLE_ID || target.id === PIN_SECTION_ID || target.id === USAGE_BTN_ID) return true;
        return false;
    }

    function isChatMutation(mutations) {
        for (const m of mutations) {
            const target = m.target;
            if (isSelfNode(target)) continue;
            if (typeof target.closest === 'function' && target.closest('infinite-scroller.chat-history, .conversation-container, chat-window, input-area-v2, .trailing-actions-wrapper, [data-test-id="chat-app"], [data-test-id="chat-container"], [data-test-id="user-query"], [data-test-id="model-response"]')) {
                return true;
            }
        }
        return false;
    }

    function scheduleUsageMountSync(delay = 220) {
        if (usageMountTimer) return;
        usageMountTimer = setTimeout(() => {
            usageMountTimer = null;
            if (activeConfig.usageWidgetEnabled && usageWidgetApi) {
                usageWidgetApi.syncMount();
            }
        }, delay);
    }

    // 轮次列表浅层观察器：仅监听整轮增删，避开流式输出和输入期的高频变动
    function attachTurnListObserver() {
        const root = lastDetectedTurnListRoot;
        if (!root || !root.isConnected || root === boundTurnListRoot) return;
        if (turnListObserver) {
            turnListObserver.disconnect();
            turnListObserver = null;
        }
        boundTurnListRoot = root;
        turnListObserver = new MutationObserver(() => {
            if (typeof scheduleTurnNavSync === 'function') scheduleTurnNavSync(150);
            if (activeConfig.wideEnabled) scheduleWidthAnchorSync(150);
        });
        turnListObserver.observe(root, { childList: true, subtree: false });
    }

    function attachSidebarObserver() {
        const convList = getConversationListRoot();
        if (!convList || !convList.isConnected || convList === boundSidebarRoot) return;
        if (sidebarObserver) {
            sidebarObserver.disconnect();
            sidebarObserver = null;
        }
        boundSidebarRoot = convList;
        sidebarObserver = new MutationObserver(() => {
            if (activeConfig.pinCollapseEnabled) schedulePinRun(120);
        });
        sidebarObserver.observe(convList, { childList: true, subtree: true });
    }

    function bootstrapDOMFeatures() {
        applyWidthConfig(activeConfig);
        applyPinConfig(activeConfig);
        installModelListeners();
        scheduleInitialThemeSync();
        initSettingsUI();

        if (document.body) {
            pinObserver = new MutationObserver((mutations) => {
                // 油猴沙箱下 Angular 路由变化可能不经过当前 history，顺手做一次路径比对
                if ((window.location.pathname || '') !== lastKnownPathname) {
                    handleRouteChange(false);
                    return;
                }
                // 额度圆环脱离文档时重新挂载
                if (activeConfig.usageWidgetEnabled && usageWidgetApi && !usageWidgetApi.isMounted()) {
                    scheduleUsageMountSync(200);
                }
                // 侧栏节点被替换后刷新导航条的侧栏绑定与位置
                if (typeof maybeRebindSideNav === 'function') maybeRebindSideNav();
                // 侧栏观察器或置顶入口未挂载时重新绑定与扫描
                const needPinSectionMount = activeConfig.pinDisplayMode === 'sections' && (!pinSectionEl || !pinSectionEl.isConnected);
                if (activeConfig.pinCollapseEnabled && (!boundSidebarRoot || !boundSidebarRoot.isConnected || !document.getElementById(PIN_TOGGLE_ID) || needPinSectionMount)) {
                    const convList = getConversationListRoot();
                    if (isElementVisible(convList)) {
                        attachSidebarObserver();
                        schedulePinRun(120);
                    }
                }
                // 轮次列表观察器未挂载或已断开时兜底重扫
                if (!boundTurnListRoot || !boundTurnListRoot.isConnected) {
                    if (isChatMutation(mutations)) {
                        if (typeof scheduleTurnNavSync === 'function') scheduleTurnNavSync(240);
                        if (activeConfig.wideEnabled) scheduleWidthAnchorSync(220);
                    }
                }
            });
            pinObserver.observe(document.body, { childList: true, subtree: true });
        }

        let bootCount = 0;
        bootInterval = setInterval(() => {
            if (activeConfig.pinCollapseEnabled) {
                schedulePinRun(50);
            }
            if ((activeConfig.turnNavEnabled || activeConfig.backToTopEnabled || activeConfig.longChatOptEnabled) && typeof scheduleTurnNavSync === 'function') {
                scheduleTurnNavSync(80);
            }
            if (activeConfig.usageWidgetEnabled && usageWidgetApi) {
                usageWidgetApi.syncMount();
            }
            if (activeConfig.wideEnabled) {
                scheduleWidthAnchorSync(60);
            }
            if (++bootCount > 10) {
                clearInterval(bootInterval);
                bootInterval = null;
            }
        }, 350);

        if (typeof GM_registerMenuCommand === 'function') {
            try {
                GM_registerMenuCommand(t('menuCommand', null, detectBrowserLanguage()), () => {
                    if (typeof openSettingsModal === 'function') {
                        openSettingsModal();
                    }
                });
            } catch (_) { }
        }
    }

    if (document.readyState === 'loading') {
        document.addEventListener('DOMContentLoaded', bootstrapDOMFeatures, { once: true });
    } else {
        bootstrapDOMFeatures();
    }

    window.__GEMINI_ENHANCER_CLEANUP__ = function () {
        if (pinObserver) {
            pinObserver.disconnect();
            pinObserver = null;
        }
        if (turnListObserver) {
            turnListObserver.disconnect();
            turnListObserver = null;
        }
        if (sidebarObserver) {
            sidebarObserver.disconnect();
            sidebarObserver = null;
        }
        if (themeObserver) {
            themeObserver.disconnect();
            themeObserver = null;
        }
        if (bootInterval) {
            clearInterval(bootInterval);
            bootInterval = null;
        }
        if (usageMountTimer) {
            clearTimeout(usageMountTimer);
            usageMountTimer = null;
        }
        if (widthAnchorTimer) {
            clearTimeout(widthAnchorTimer);
            widthAnchorTimer = null;
        }
        cachedSideScroller = null;
        boundTurnListRoot = null;
        boundSidebarRoot = null;
        lastDetectedTurnListRoot = null;
        document.querySelectorAll(
            '[data-gem-enh-content-limit], [data-gem-enh-input-limit], [data-gem-enh-table-wrap], [data-gem-enh-turn-cv], [data-gem-enh-strict-box]'
        ).forEach((el) => {
            el.removeAttribute('data-gem-enh-content-limit');
            el.removeAttribute('data-gem-enh-input-limit');
            el.removeAttribute('data-gem-enh-table-wrap');
            el.removeAttribute('data-gem-enh-turn-cv');
            el.removeAttribute('data-gem-enh-strict-box');
        });
        if (keydownHandler) {
            window.removeEventListener('keydown', keydownHandler, true);
            keydownHandler = null;
        }
        if (edgeMouseMoveHandler) {
            window.removeEventListener('mousemove', edgeMouseMoveHandler);
            edgeMouseMoveHandler = null;
        }
        if (edgeMouseDownHandler) {
            window.removeEventListener('mousedown', edgeMouseDownHandler, true);
            edgeMouseDownHandler = null;
        }
        if (edgeMouseLeaveHandler) {
            document.removeEventListener('mouseleave', edgeMouseLeaveHandler);
            window.removeEventListener('blur', edgeMouseLeaveHandler);
            edgeMouseLeaveHandler = null;
        }
        if (typeof teardownTurnNav === 'function') {
            teardownTurnNav();
            teardownTurnNav = null;
        }
        if (pinPopoverApi) {
            pinPopoverApi.teardown();
        }
        if (usageWidgetApi) {
            usageWidgetApi.teardown();
        }
        if (typeof teardownTimestampSniffer === 'function') {
            teardownTimestampSniffer();
        }
        teardownPinFeature();
        teardownModelListeners();
        cancelPendingThemeCheck();
        const host = document.getElementById(UI_HOST_ID);
        if (host) host.remove();
        const ws = document.getElementById(WIDTH_STYLE_ID);
        if (ws) ws.remove();
        const ps = document.getElementById(PIN_STYLE_ID);
        if (ps) ps.remove();
    };
})();
