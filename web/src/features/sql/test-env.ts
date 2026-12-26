/**
 * jsdom 里驱动 CodeMirror 需要的补齐：Range 的客户端矩形。
 * 补齐逻辑与编辑器共用（`./dom-range`），任何渲染 SQL 工作区的测试都不需要单独准备环境；
 * 测试文件显式引入本模块，是为了表明它依赖这个环境。
 */
import { ensureRangeRects } from './dom-range';

ensureRangeRects();
