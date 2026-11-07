import { Editor, Extension } from "@tiptap/core";
import StarterKit from "@tiptap/starter-kit";
import { TaskItem, TaskList } from "@tiptap/extension-list";
import { Placeholder } from "@tiptap/extensions";
import { Markdown } from "@tiptap/markdown";

/** 커서가 있는 할 일 줄의 체크 상태를 뒤집는다. 할 일 줄이 아니면 false. */
function toggleCurrentTask(editor: Editor): boolean {
  const { state, view } = editor;
  const { $from } = state.selection;
  for (let depth = $from.depth; depth > 0; depth--) {
    const node = $from.node(depth);
    if (node.type.name === "taskItem") {
      const pos = $from.before(depth);
      view.dispatch(
        state.tr.setNodeMarkup(pos, undefined, { ...node.attrs, checked: !node.attrs.checked }),
      );
      return true;
    }
  }
  return false;
}

/** 노트 전용 단축키: Ctrl+Enter 체크 전환, Ctrl+L 할 일 줄 전환 */
const NoteShortcuts = Extension.create({
  name: "noteShortcuts",
  addKeyboardShortcuts() {
    return {
      "Mod-Enter": () => {
        toggleCurrentTask(this.editor);
        return true; // 할 일 줄이 아니어도 기본 동작(줄바꿈)은 막는다
      },
      "Mod-l": () => this.editor.chain().focus().toggleTaskList().run(),
    };
  },
});

export type EditorHooks = {
  onChange: (markdown: string) => void;
  onBlur: () => void;
  openLink: (href: string) => void;
};

export function createEditor(el: HTMLElement, markdown: string, hooks: EditorHooks): Editor {
  const editor: Editor = new Editor({
    element: el,
    content: markdown,
    contentType: "markdown",
    extensions: [
      StarterKit.configure({
        heading: { levels: [1, 2] },
        // 기획서 범위 밖: 코드, 인용, 구분선, 취소선, 밑줄
        code: false,
        codeBlock: false,
        blockquote: false,
        horizontalRule: false,
        strike: false,
        underline: false,
        link: {
          openOnClick: false,
          autolink: true,
          linkOnPaste: true,
          defaultProtocol: "https",
        },
      }),
      TaskList,
      TaskItem.configure({ nested: true }),
      Placeholder.configure({ placeholder: "메모하거나 [ ] 로 할 일을 적어 보세요" }),
      Markdown,
      NoteShortcuts,
    ],
    editorProps: {
      // 붙여넣기는 서식 없는 텍스트로 받되, 마크다운 문법은 해석한다.
      handlePaste: (_view, event) => {
        const text = event.clipboardData?.getData("text/plain");
        if (!text) return false;
        // 한 줄짜리 URL을 선택 영역 위에 붙이면 Link 확장이 링크로 감싸도록 맡긴다.
        if (!editor.state.selection.empty && /^https?:\/\/\S+$/.test(text.trim())) return false;
        editor.commands.insertContent(text, { contentType: "markdown" });
        return true;
      },
      // Ctrl+클릭으로 링크를 기본 브라우저에서 연다.
      handleClick: (_view, _pos, event) => {
        if (!event.ctrlKey) return false;
        const a = (event.target as HTMLElement | null)?.closest("a");
        if (!a?.href) return false;
        hooks.openLink(a.href);
        return true;
      },
    },
    onUpdate: ({ editor }) => hooks.onChange(editor.getMarkdown()),
    onBlur: () => hooks.onBlur(),
  });
  return editor;
}
