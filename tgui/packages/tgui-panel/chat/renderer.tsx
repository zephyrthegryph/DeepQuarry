/**
 * @file
 * @copyright 2020 Aleksej Komarov
 * @license MIT
 */

import { createRoot } from 'react-dom/client';
import { reportUiError } from 'tgui/errors';
import { createLogger } from 'tgui/logging';
import { Tooltip } from 'tgui-core/components';
import { EventEmitter } from 'tgui-core/events';
import { classes } from 'tgui-core/react';
import { store } from '../events/store';
import { currentPageAtom, scrollTrackingAtom } from './atoms';
import { exportToDisk } from './chatExport';
import {
  IMAGE_RETRY_DELAY,
  IMAGE_RETRY_LIMIT,
  IMAGE_RETRY_MESSAGE_AGE,
  MESSAGE_PRUNE_INTERVAL,
  MESSAGE_TYPE_INTERNAL,
} from './constants';
import { createMessageNode } from './messageNode';
import {
  canPageAcceptType,
  canStoreType,
  resolveMessageType,
  createMessage,
  isSameMessage,
  serializeMessage,
} from './model';
import { linkifyNode } from './replaceInTextNode';
import {
  anchoredScrollTop,
  type ResizeSnapshot,
  recallChatScroll,
  rememberChatScroll,
} from './scrollState';
import type { Page, SerializedMessage } from './types';

/** How long a restored scroll is held while the log lays out. */
const RESTORE_HOLD_MS = 2000;

const logger = createLogger('chatRenderer');

// We consider this as the smallest possible scroll offset
// that is still trackable.
const SCROLL_TRACKING_TOLERANCE = 24;

/**
 * The chat's fixed limits (no setting changes them): how many lines the chat
 * box keeps, how many are kept to restore after a reload, and how far back and
 * how recently an identical message is folded into the previous one.
 */
export const VISIBLE_MESSAGE_LIMIT = 2500;
export const PERSISTENT_MESSAGE_LIMIT = 1000;
export const COMBINE_MESSAGE_LIMIT = 5;
export const COMBINE_INTERVAL_SECONDS = 5;
/** Seconds between saves of the stored log. */
export const SAVE_INTERVAL_SECONDS = 10;

// List of injectable component names to the actual type
export const TGUI_CHAT_COMPONENTS = {
  Tooltip,
};

// List of injectable attibute names mapped to their proper prop
// We need this because attibutes don't support lowercase names
export const TGUI_CHAT_ATTRIBUTES_TO_PROPS = {
  position: 'position',
  content: 'content',
};

function stripNewLineFlood(text: string): string {
  text = text.replace(/((\n)\2{2})\2+/g, '$1');
  return text;
}

function createReconnectedNode(): HTMLElement {
  const node = document.createElement('div');
  node.className = 'Chat__reconnected';
  const label = document.createElement('span');
  label.textContent = 'Reconnected';
  node.appendChild(label);
  return node;
}

function handleImageError(e: ErrorEvent) {
  setTimeout(() => {
    /** @type {HTMLImageElement} */
    const node = e.target as HTMLImageElement;
    if (!node) {
      return;
    }
    const attempts =
      parseInt(node.getAttribute('data-reload-n') || '', 10) || 0;
    if (attempts >= IMAGE_RETRY_LIMIT) {
      return;
    }
    const src = node.src;
    node.src = '';
    node.src = `${src}#${attempts}`;
    node.setAttribute('data-reload-n', (attempts + 1).toString());
  }, IMAGE_RETRY_DELAY);
}

/**
 * Assigns a "times-repeated" badge to the message.
 */
function updateMessageBadge(message: SerializedMessage) {
  const { node, times } = message;
  if (!node || !times || typeof node === 'string') {
    // Nothing to update
    return;
  }
  const foundBadge = (node as HTMLElement).querySelector('.Chat__badge');
  const badge = foundBadge || document.createElement('div');
  badge.textContent = times.toString();
  badge.className = classes(['Chat__badge', 'Chat__badge--animate']);
  requestAnimationFrame(() => {
    badge.className = 'Chat__badge';
  });
  if (!foundBadge) {
    node.appendChild(badge);
  }
}

class ChatRenderer {
  rootNode: HTMLElement | null;
  queue: SerializedMessage[];
  messages: SerializedMessage[];
  archivedMessages: SerializedMessage[];
  visibleMessages: SerializedMessage[];
  page: Page | null;
  events: EventEmitter;
  logLimit: number;
  logEnable: boolean;
  roundId: null | number;
  storedTypes: Record<string, boolean>;
  scrollNode: HTMLElement | null;
  /** True while a restored scroll position is being held (restoreScroll). */
  restoring = false;
  scrollTracking: boolean;
  handleScroll: (type: any) => void;
  ensureScrollTracking: () => void;
  databaseBackendEnabled: boolean;
  lastScrollHeight: number;
  sizeSnapshot: ResizeSnapshot;
  sizeObserver: ResizeObserver | null;
  ttsVoice = '';
  ttsCategories: Record<string, boolean> = {};

  constructor() {
    this.rootNode = null;
    this.queue = [];
    this.messages = [];
    this.archivedMessages = [];
    this.visibleMessages = [];
    this.page = null;
    this.events = new EventEmitter();
    // Adjustables
    this.logLimit = 0;
    this.logEnable = true;
    this.roundId = null;
    this.storedTypes = {};
    this.databaseBackendEnabled = false;
    // Scroll handler
    this.scrollNode = null;
    this.scrollTracking = true;
    this.lastScrollHeight = 0;
    this.sizeSnapshot = { height: 0, top: 0, tracking: true };
    this.sizeObserver = null;
    this.handleScroll = (evt) => {
      const node = this.scrollNode;
      if (!node) {
        return;
      }
      const height = node.scrollHeight;
      const bottom = node.scrollTop + node.offsetHeight;
      const scrollTracking =
        Math.abs(height - bottom) < SCROLL_TRACKING_TOLERANCE ||
        this.lastScrollHeight === 0;
      if (scrollTracking !== this.scrollTracking) {
        this.scrollTracking = scrollTracking;
        store.set(scrollTrackingAtom, scrollTracking);
        logger.debug('tracking', this.scrollTracking);
      }
      // Only while the box keeps its height: a resize's own clamped scroll is not where the player had been (watchResize()).
      if (node.clientHeight === this.sizeSnapshot.height) {
        this.sizeSnapshot = {
          height: node.clientHeight,
          top: node.scrollTop,
          tracking: scrollTracking,
        };
      }
      // The restore's own scrolls are not the player's: they must not overwrite what is being restored.
      if (!this.restoring) {
        rememberChatScroll({ top: node.scrollTop, tracking: scrollTracking });
      }
    };
    // Periodic message pruning
    setInterval(() => this.pruneMessages(), MESSAGE_PRUNE_INTERVAL);
  }

  isReady() {
    return this.rootNode && this.page;
  }

  mount(node) {
    // The chat moves to a new element (popped out and back in): the messages go into it. The old root is not nested inside the new
    // one, which would pad the text twice (both are the .Chat box).
    if (this.rootNode && this.rootNode !== node) {
      const old = this.rootNode;
      while (old.firstChild) {
        node.appendChild(old.firstChild);
      }
      this.rootNode = node;
    }
    // Initialize the root node
    else {
      this.rootNode = node;
    }
    // Attempts to find the scroll node on mount
    this.tryFindScrollable();
    // A real browser can mount before storage or player telemetry answers.
    // Start with the active tab now; a restored layout can change it later.
    this.page ??= store.get(currentPageAtom);
    this.tryFlushQueue();
    this.restoreScroll();
  }

  /**
   * Puts the scroll back where the chat was left (scrollState.ts): at the newest line when it was pinned, else at its position. The
   * log arrives and lays out after the mount, so the restore holds for a moment and stops at the player's first wheel or drag.
   */
  restoreScroll() {
    const node = this.scrollNode;
    if (!node) return;
    this.restoring = true;
    recallChatScroll().then((state) => {
      if (!state || this.scrollNode !== node) {
        this.restoring = false;
        return;
      }
      const until = Date.now() + RESTORE_HOLD_MS;
      const apply = () => {
        if (state.tracking) {
          node.scrollTop = node.scrollHeight;
        } else {
          node.scrollTop = state.top;
        }
      };
      const stop = () => {
        this.restoring = false;
        observer.disconnect();
        node.removeEventListener('wheel', stop);
        node.removeEventListener('pointerdown', stop);
      };
      const observer = new ResizeObserver(() => {
        if (Date.now() > until) {
          stop();
          return;
        }
        apply();
      });
      if (this.rootNode) observer.observe(this.rootNode);
      node.addEventListener('wheel', stop, { passive: true });
      node.addEventListener('pointerdown', stop);
      apply();
      setTimeout(stop, RESTORE_HOLD_MS);
    });
  }

  tryFlushQueue(doArchive = false) {
    if (this.isReady() && this.queue.length > 0) {
      this.processBatch(this.queue, { doArchive: doArchive });
      this.queue = [];
      // In case we had no vaclid scroll node before
      this.tryFindScrollable();
      setTimeout(() => {
        this.scrollToBottom();
      });
    }
  }

  assignStyle(style = {}) {
    for (const key of Object.keys(style)) {
      if (this.rootNode) {
        this.rootNode.style.setProperty(key, style[key]);
      }
    }
  }

  scrollToBottom() {
    // scrollHeight is always bigger than scrollTop and is
    // automatically clamped to the valid range.
    if (this.scrollNode) {
      this.scrollNode.scrollTop = this.scrollNode.scrollHeight;
    }
  }

  tryFindScrollable() {
    // Find scrollable parent
    this.scrollNode?.removeEventListener('scroll', this.handleScroll);
    this.scrollNode = document.getElementById('chat-pane');
    this.scrollNode?.addEventListener('scroll', this.handleScroll);
    this.watchResize();
  }

  /**
   * The log's box gets taller or shorter (the column boundary dragged, the window resized): the bottom stays where it was. A log
   * pinned to the newest line stays pinned; one scrolled up keeps its bottom-edge message at the same distance from the bottom edge
   * (anchoredScrollTop), so nothing scrolls up as the pane grows.
   */
  watchResize() {
    this.sizeObserver?.disconnect();
    this.sizeObserver = null;
    const node = this.scrollNode;
    if (!node || typeof ResizeObserver === 'undefined') return;
    this.sizeSnapshot = {
      height: node.clientHeight,
      top: node.scrollTop,
      tracking: this.scrollTracking,
    };
    this.sizeObserver = new ResizeObserver(() => {
      const before = this.sizeSnapshot;
      const height = node.clientHeight;
      if (height === before.height) return;
      this.sizeSnapshot = { ...before, height };
      // A first measure, or a restore in progress (its own observer holds the position): nothing to anchor.
      if (before.height === 0 || this.restoring) return;
      const top = anchoredScrollTop(before, height, node.scrollHeight);
      logger.debug('resize', before.height, '->', height, 'top', top);
      node.scrollTop = top;
    });
    this.sizeObserver.observe(node);
  }

  setChatOptions(
    logEnable: boolean,
    logLimit: number,
    storedTypes: Record<string, boolean>,
    roundId: number | null,
    databaseBackendEnabled: boolean,
    ttsVoice: string,
    ttsCategories: Record<string, boolean>,
  ) {
    this.logEnable = logEnable;
    this.logLimit = logLimit;
    this.storedTypes = storedTypes;
    this.roundId = roundId;
    this.databaseBackendEnabled = databaseBackendEnabled;
    this.ttsVoice = ttsVoice;
    this.ttsCategories = ttsCategories;
  }

  changePage(page: Page) {
    if (!this.isReady()) {
      this.page = page;
      this.tryFlushQueue();
      return;
    }
    this.page = page;
    // Fast clear of the root node
    if (this.rootNode) {
      this.rootNode.textContent = '';
    }
    this.visibleMessages = [];
    // Re-add message nodes
    const fragment = document.createDocumentFragment();
    let node;
    for (const message of this.messages) {
      if (canPageAcceptType(page, message.type)) {
        node = message.node;
        fragment.appendChild(node);
        this.visibleMessages.push(message);
      }
    }
    if (node && this.rootNode) {
      this.rootNode.appendChild(fragment);
      node.scrollIntoView();
    }
  }

  getCombinableMessage(predicate: SerializedMessage) {
    const now = Date.now();
    const len = this.visibleMessages.length;
    const from = len - 1;
    const to = Math.max(0, len - COMBINE_MESSAGE_LIMIT);
    for (let i = from; i >= to; i--) {
      const message = this.visibleMessages[i];

      const matches =
        // Is not an internal message
        !message.type.startsWith(MESSAGE_TYPE_INTERNAL) &&
        // Text payload must fully match
        isSameMessage(message, predicate) &&
        // Must land within the specified time window
        now < message.createdAt + COMBINE_INTERVAL_SECONDS * 1000;
      if (matches) {
        return message;
      }
    }
    return null;
  }

  tryTTS(message: SerializedMessage, node: HTMLElement) {
    if (this.ttsCategories[message.type]) {
      const utterance = new SpeechSynthesisUtterance(node.innerText);

      const voice = window.speechSynthesis
        .getVoices()
        .find((val) => val.name === this.ttsVoice);
      utterance.voice = voice || null;

      window.speechSynthesis.speak(utterance);
    }
  }

  // eslint-disable-next-line complexity
  processBatch(
    batch: SerializedMessage[],
    options: {
      prepend?: boolean;
      notifyListeners?: boolean;
      doArchive?: boolean;
    } = {},
  ) {
    const { prepend, notifyListeners = true, doArchive = false } = options;
    const now = Date.now();
    // Queue up messages until chat is ready
    if (!this.isReady()) {
      if (prepend) {
        this.queue = [...batch, ...this.queue];
      } else {
        this.queue = [...this.queue, ...batch];
      }
      return;
    }
    // Store last scroll position
    if (this.scrollNode) {
      this.lastScrollHeight = this.scrollNode.scrollHeight;
    }
    // Insert messages
    const fragment = document.createDocumentFragment();
    // Keep the late history before live lines in the saved and visible lists
    // as well as the DOM, including after a tab switch or a remount.
    const messages = prepend ? [] : this.messages;
    const visible = prepend ? [] : this.visibleMessages;
    const countByType = {};
    let node;
    for (const payload of batch) {
      const message = createMessage(payload);
      // Combine messages
      const combinable = prepend ? null : this.getCombinableMessage(message);
      if (combinable) {
        combinable.times = (combinable.times || 1) + 1;
        updateMessageBadge(combinable);
        continue;
      }
      // Reuse message node
      if (message.node) {
        node = message.node;
      }
      // Reconnected
      else if (message.type === 'internal/reconnected') {
        node = createReconnectedNode();
      }
      // Create message node
      else {
        node = createMessageNode();
        // Payload is plain text
        if (message.text) {
          message.text = stripNewLineFlood(message.text); // Do not allow more than 3 new lines in a row
          node.textContent = message.text;
        }
        // Payload is HTML
        else if (message.html) {
          message.html = stripNewLineFlood(message.html); // Do not allow more than 3 new lines in a row
          node.innerHTML = message.html;
        } else {
          logger.error('Error: message is missing text payload', message);
          reportUiError({
            kind: 'chat-message',
            name: 'Chat',
            error: 'message is missing text payload',
            outcome: 'continued',
          });
        }
        // Get all nodes in this message that want to be rendered like jsx
        const nodes = node.querySelectorAll('[data-component]');
        for (let i = 0; i < nodes.length; i++) {
          const childNode = nodes[i];
          const targetName = childNode.getAttribute('data-component');
          // Let's pull out the attibute info we need
          const outputProps = {};
          for (let j = 0; j < childNode.attributes.length; j++) {
            const attribute = childNode.attributes[j];

            let working_value = attribute.nodeValue;
            // We can't do the "if it has no value it's truthy" trick
            // Because getAttribute returns "", not null. Hate IE
            if (working_value === '$true') {
              working_value = true;
            } else if (working_value === '$false') {
              working_value = false;
            } else if (!Number.isNaN(working_value)) {
              const parsed_float = parseFloat(working_value);
              if (!Number.isNaN(parsed_float)) {
                working_value = parsed_float;
              }
            }

            let canon_name = attribute.nodeName.replace('data-', '');
            // html attributes don't support upper case chars, so we need to map
            canon_name = TGUI_CHAT_ATTRIBUTES_TO_PROPS[canon_name];
            outputProps[canon_name] = working_value;
          }
          // Security: validate targetName is an own, known key before rendering.
          // Prevents untrusted stored HTML from instantiating arbitrary components.
          if (!targetName || !Object.hasOwn(TGUI_CHAT_COMPONENTS, targetName)) {
            continue;
          }

          const oldHtml = { __html: childNode.innerHTML };
          while (childNode.firstChild) {
            childNode.removeChild(childNode.firstChild);
          }
          const Element = TGUI_CHAT_COMPONENTS[targetName];

          const reactRoot = createRoot(childNode);

          reactRoot.render(
            <Element {...outputProps}>
              {/** biome-ignore lint/security/noDangerouslySetInnerHtml: Chat renderer renders trusted server-built HTML inside a validated whitelisted component */}
              <span dangerouslySetInnerHTML={oldHtml} />
            </Element>,
          );
        }

        // Linkify text
        const linkifyNodes = node.querySelectorAll('.linkify');
        for (let i = 0; i < linkifyNodes.length; ++i) {
          linkifyNode(linkifyNodes[i]);
        }
        // Assign an image error handler
        if (now < message.createdAt + IMAGE_RETRY_MESSAGE_AGE) {
          const imgNodes = node.querySelectorAll('img');
          for (let i = 0; i < imgNodes.length; i++) {
            const imgNode = imgNodes[i];
            imgNode.addEventListener('error', handleImageError);
          }
        }
      }
      // Store the node in the message
      message.node = node;
      // Query all possible selectors to find out the message type
      // A type DM set is kept; else the selectors sort it; else it is filed as Info
      message.type = resolveMessageType(
        message.type,
        node,
        (message.text || message.html || '').toString().slice(0, 120),
      );
      updateMessageBadge(message);
      if (!countByType[message.type]) {
        countByType[message.type] = 0;
      }
      countByType[message.type] += 1;
      // TODO: Detect duplicates
      messages.push(message);

      // TTS
      // Only TTS on new messages
      if (doArchive) {
        this.tryTTS(message, node);
      }

      if (
        doArchive &&
        this.logEnable &&
        !this.databaseBackendEnabled &&
        this.storedTypes &&
        canStoreType(this.storedTypes, message.type)
      ) {
        message.roundId = this.roundId;
        if (
          this.logLimit > 0 &&
          this.archivedMessages.length >= this.logLimit + 1
        ) {
          this.archivedMessages = this.archivedMessages.slice(
            -(this.logLimit - 1),
          );
        } else if (
          this.logLimit > 0 &&
          this.archivedMessages.length >= this.logLimit
        ) {
          this.archivedMessages.shift();
        }
        this.archivedMessages.push(serializeMessage(message, true)); // TODO: Actually having a better message archiving maybe for exports?
      }
      if (this.page && canPageAcceptType(this.page, message.type)) {
        fragment.appendChild(node);
        visible.push(message);
      }
    }
    if (prepend) {
      this.messages = messages.concat(this.messages);
      this.visibleMessages = visible.concat(this.visibleMessages);
    }
    if (node && this.rootNode) {
      const firstChild = this.rootNode.childNodes[0];
      if (prepend && firstChild) {
        this.rootNode.insertBefore(fragment, firstChild);
      } else {
        this.rootNode.appendChild(fragment);
      }
      if (this.scrollTracking) {
        setTimeout(() => this.scrollToBottom());
      }
    }
    // Notify listeners that we have processed the batch
    if (notifyListeners) {
      this.events.emit('batchProcessed', countByType);
    }
  }

  pruneMessages() {
    if (!this.isReady()) {
      return;
    }
    // Delay pruning because user is currently interacting
    // with chat history
    if (!this.scrollTracking) {
      logger.debug('pruning delayed');
      return;
    }
    // Visible messages
    {
      const messages = this.visibleMessages;
      const fromIndex = Math.max(0, messages.length - VISIBLE_MESSAGE_LIMIT);
      if (fromIndex > 0) {
        this.visibleMessages = messages.slice(fromIndex);
        for (let i = 0; i < fromIndex; i++) {
          const message = messages[i];
          if (this.rootNode && message.node) {
            this.rootNode.removeChild(message.node as Node);
          }
          // Mark this message as pruned
          message.node = 'pruned';
        }
        // Remove pruned messages from the message array

        this.messages = this.messages.filter(
          (message) => message.node !== 'pruned',
        );
        logger.log(`pruned ${fromIndex} visible messages`);
      }
    }
    // All messages
    {
      const fromIndex = Math.max(
        0,
        this.messages.length - PERSISTENT_MESSAGE_LIMIT,
      );
      if (fromIndex > 0) {
        this.messages = this.messages.slice(fromIndex);
        logger.log(`pruned ${fromIndex} stored messages`);
      }
    }
  }

  /**
   * @clearChat
   * @copyright 2023
   * @author Cheffie
   * @link https://github.com/CheffieGithub
   * @license MIT
   */
  clearChat() {
    const messages = this.visibleMessages;
    this.visibleMessages = [];
    for (let i = 0; i < messages.length; i++) {
      const message = messages[i];
      if (this.rootNode && message.node instanceof HTMLElement) {
        this.rootNode.removeChild(message.node);
      }
      // Mark this message as pruned
      message.node = 'pruned';
    }
    // Remove pruned messages from the message array
    this.messages = this.messages.filter(
      (message) => message.node !== 'pruned',
    );
    logger.log(`Cleared chat`);
  }

  saveToDisk(
    logLineCount: number = 0,
    startLine: number = 0,
    endLine: number = 0,
    startRound: number = 0,
    endRound: number = 0,
  ) {
    // Compile currently loaded stylesheets as CSS text
    let cssText = '';
    const styleSheets = document.styleSheets;
    for (let i = 0; i < styleSheets.length; i++) {
      const cssRules = styleSheets[i].cssRules;
      for (let i = 0; i < cssRules.length; i++) {
        const rule = cssRules[i];
        if (rule && typeof rule.cssText === 'string') {
          cssText += `${rule.cssText}\n`;
        }
      }
    }
    cssText += 'body, html { background-color: #141414 }\n';
    // Compile chat log as HTML text

    if (this.databaseBackendEnabled) {
      exportToDisk(
        cssText,
        startRound,
        endRound,
        this.page,
      );
    } else {
      // Fetch from chat storage
      let messagesHtml = '';
      let tmpMsgArray: SerializedMessage[] = [];
      if (startLine || endLine) {
        if (!endLine) {
          tmpMsgArray = this.archivedMessages.slice(startLine);
        } else {
          tmpMsgArray = this.archivedMessages.slice(startLine, endLine);
        }
        if (logLineCount > 0) {
          tmpMsgArray = tmpMsgArray.slice(-logLineCount);
        }
      } else if (logLineCount > 0) {
        tmpMsgArray = this.archivedMessages.slice(-logLineCount);
      } else {
        tmpMsgArray = this.archivedMessages;
      }

      // for (let message of this.visibleMessages) { // TODO: Actually having a better message archiving maybe for exports?
      for (const message of tmpMsgArray) {
        // Filter messages according to active tab for export
        if (this.page && canPageAcceptType(this.page, message.type)) {
          messagesHtml += `${message.html}\n`;
        }
        // if (message.node) {
        //  messagesHtml += message.node.outerHTML + '\n';
        // }
      }

      // Create a page
      const pageHtml =
        '<!doctype html>\n' +
        '<html>\n' +
        '<head>\n' +
        '<title>SS13 Chat Log</title>\n' +
        '<style>\n' +
        cssText +
        '</style>\n' +
        '</head>\n' +
        '<body>\n' +
        '<div class="Chat">\n' +
        messagesHtml +
        '</div>\n' +
        '</body>\n' +
        '</html>\n';
      // Create and send a nice blob
      const blob = new Blob([pageHtml], { type: 'text/plain' });
      const timestamp = new Date()
        .toISOString()
        .substring(0, 19)
        .replace(/[-:]/g, '')
        .replace('T', '-');
      Byond.saveBlob(blob, `ss13-chatlog-${timestamp}.html`, '.html');
    }
  }

  purgeMessageArchive() {
    this.archivedMessages = [];
  }

  getStoredMessages() {
    return this.archivedMessages.length;
  }
}

// Make chat renderer global so that we can continue using the same
// instance after hot code replacement.

if (!window.__chatRenderer__) {
  window.__chatRenderer__ = new ChatRenderer();
}

export const chatRenderer: ChatRenderer = window.__chatRenderer__;
