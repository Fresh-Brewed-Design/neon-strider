import { useRef, useState, type RefObject } from "react";
import { BookOpen, CheckCircle2, CircleSlash, FileUp, Loader2, QrCode as QrIcon, XCircle } from "lucide-react";
import { ActionStatus } from "../../components/ActionStatus";
import { Either } from "../../components/Swap";
import { useAction } from "../../components/useAction";
import type { DataHavenProject, ProjectCheck } from "../../ipc";
import { Hint, Label, NeonButton } from "../ui";
import { cx, post } from "../util";
import { GUIDE_HINT, OWN_OFFER, PASSWORD_KEPT, QR_HOLDS, SWITCH_SIGNS_OUT, usingOwn } from "./dataHavenText";
import { INPUT_CLASS, OutlineButton } from "./fields";

/**
 * USE YOUR OWN PROJECT (#568): paste a Firebase web config (or pick its file), TEST it, show it as
 * a QR code for the phone, or go back to the built-in project. Rust checks and keeps the config
 * (`data_haven.rs`, `cloud/config.rs`) and runs TEST (`cloud/check.rs`); this only sends commands
 * and shows `data_haven.project`.
 */
export function OwnProject({
  project,
  open,
  onOpen,
  pasteRef,
}: {
  project: DataHavenProject;
  /** The paste box shows (opened from the refusal line, or with no built-in project). */
  open: boolean;
  onOpen: () => void;
  pasteRef: RefObject<HTMLTextAreaElement | null>;
}) {
  const own = project.own;
  const [changing, setChanging] = useState(false);
  return (
    <div className="flex flex-col gap-1.5">
      <Label>Use your own project</Label>
      {own ? (
        <InUse project={project} projectId={own.projectId} onChange={() => setChanging(true)} />
      ) : !open ? (
        <div className="flex flex-col gap-1">
          <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
            <OutlineButton onClick={onOpen}>Use your own project</OutlineButton>
          </div>
          <Hint>{OWN_OFFER}</Hint>
        </div>
      ) : null}
      {(open && !own) || changing ? <Paste pasteRef={pasteRef} onSaved={() => setChanging(false)} /> : null}
    </div>
  );
}

/** The own project in use: TEST with its checks under it, SHOW QR, USE BUILT-IN. */
function InUse({ project, projectId, onChange }: { project: DataHavenProject; projectId: string; onChange: () => void }) {
  const test = useAction();
  const builtIn = useAction();
  const [qr, setQr] = useState(false);
  const testing = test.pending || project.testing;
  return (
    <div className="flex flex-col gap-1.5">
      <p className="font-mono text-xs text-neon-cyan [overflow-wrap:anywhere]">{usingOwn(projectId)}</p>
      <div className="flex flex-wrap items-center gap-2">
        <NeonButton
          disabled={testing}
          onClick={() => void test.run(post({ type: "data_haven_test_project" }))}
          className="flex items-center gap-2 px-4 py-2"
        >
          {testing && <Loader2 size={14} className="animate-spin" />}
          <Either on={testing} yes="Testing…" no="Test" glitch />
        </NeonButton>
        <OutlineButton aria-expanded={qr} onClick={() => setQr(!qr)} className="flex items-center gap-1.5">
          <QrIcon size={14} />
          <Either on={qr} yes="Hide QR" no="Show QR" />
        </OutlineButton>
        <OutlineButton onClick={onChange}>Change project</OutlineButton>
        {project.built_in && (
          <OutlineButton
            disabled={builtIn.pending}
            onClick={() => void builtIn.run(post({ type: "data_haven_use_built_in" }))}
          >
            <Either on={builtIn.pending} yes="Switching…" no="Use built-in" glitch />
          </OutlineButton>
        )}
      </div>
      <ActionStatus pending={testing && "Testing the project…"} error={test.error ?? builtIn.error} />
      {project.test && !testing && <Checks checks={project.test} />}
      {qr && project.qr.length > 0 && (
        <div className="flex flex-col gap-1">
          <QrCode rows={project.qr} />
          <Hint>{QR_HOLDS}</Hint>
        </div>
      )}
      <Hint>{SWITCH_SIGNS_OUT}</Hint>
    </div>
  );
}

/** TEST's result, one line per check: passed, failed or not checked. */
function Checks({ checks }: { checks: ProjectCheck[] }) {
  return (
    <ul aria-label="Test result" className="flex flex-col gap-1">
      {checks.map((c) => (
        <li
          key={c.sentence}
          className={cx(
            "flex items-baseline gap-2 font-mono text-xs",
            c.state === "ok" ? "text-white/80" : c.state === "failed" ? "text-neon-yellow" : "text-white/60",
          )}
        >
          <span className="shrink-0 self-center" aria-hidden>
            {c.state === "ok" ? (
              <CheckCircle2 size={12} className="text-neon-cyan" />
            ) : c.state === "failed" ? (
              <XCircle size={12} />
            ) : (
              <CircleSlash size={12} />
            )}
          </span>
          <span>{c.sentence}</span>
        </li>
      ))}
    </ul>
  );
}

/** The config's QR code, drawn from Rust's matrix with a 4-module quiet zone, dark on white. */
export function QrCode({ rows }: { rows: string[] }) {
  const quiet = 4;
  const size = rows.length + quiet * 2;
  let d = "";
  rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      if (row[x] === "1") d += `M${x + quiet} ${y + quiet}h1v1h-1z`;
    }
  });
  return (
    <svg
      role="img"
      aria-label="QR code of the project's config"
      viewBox={`0 0 ${size} ${size}`}
      shapeRendering="crispEdges"
      className="w-full max-w-[14rem] rounded"
    >
      <rect width={size} height={size} fill="#fff" />
      <path d={d} fill="#000" />
    </svg>
  );
}

/** The paste box: the web config typed or read from a file, saved by Rust. */
function Paste({ pasteRef, onSaved }: { pasteRef: RefObject<HTMLTextAreaElement | null>; onSaved: () => void }) {
  const [draft, setDraft] = useState("");
  const save = useAction();
  const pick = useAction();
  const guide = useAction();
  const fileRef = useRef<HTMLInputElement>(null);

  const saveProject = async () => {
    const ok = await save.run(async () => {
      await post({ type: "data_haven_set_project", config: draft })();
      return true;
    });
    if (ok) {
      setDraft("");
      onSaved();
    }
  };

  const readFile = (file: File | undefined) => {
    if (!file) return;
    void pick.run(async () => {
      setDraft(await file.text());
      return true;
    });
  };

  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor="datahaven-config" className="block">
        <Label>Web config</Label>
      </label>
      <textarea
        id="datahaven-config"
        ref={pasteRef}
        rows={5}
        spellCheck={false}
        autoComplete="off"
        value={draft}
        onChange={(e) => setDraft(e.target.value)}
        placeholder="Paste firebaseConfig from the Firebase console."
        className={cx(INPUT_CLASS, "w-full resize-y")}
      />
      <div className="flex flex-wrap items-center gap-2">
        <NeonButton disabled={!draft.trim() || save.pending} onClick={() => void saveProject()} className="px-4 py-2">
          <Either on={save.pending} yes="Saving…" no="Save project" glitch />
        </NeonButton>
        <OutlineButton onClick={() => fileRef.current?.click()} className="flex items-center gap-1.5">
          <FileUp size={14} />
          Pick file
        </OutlineButton>
        <input
          ref={fileRef}
          type="file"
          accept=".json,.js,.txt,application/json,text/plain"
          aria-label="Web config file"
          className="hidden"
          onChange={(e) => {
            readFile(e.target.files?.[0]);
            e.target.value = "";
          }}
        />
        <OutlineButton
          onClick={() => void guide.run(post({ type: "data_haven_open_setup_guide" }))}
          className="flex items-center gap-1.5"
        >
          <BookOpen size={14} />
          Setup guide
        </OutlineButton>
      </div>
      <ActionStatus pending={save.pending} error={save.error ?? pick.error ?? guide.error} />
      <Hint>{GUIDE_HINT}</Hint>
    </div>
  );
}

/** Email and password sign-in to the own project. The password lives only in this field until sent. */
export function EmailSignIn() {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const signIn = useAction();
  const ready = email.trim() !== "" && password !== "";

  const send = async () => {
    const ok = await signIn.run(async () => {
      await post({ type: "data_haven_sign_in_email", email, password })();
      return true;
    });
    // Never kept: cleared whether or not Firebase took it.
    setPassword("");
    if (ok) setEmail("");
  };

  return (
    <form
      className="flex flex-col gap-1.5"
      onSubmit={(e) => {
        e.preventDefault();
        if (ready && !signIn.pending) void send();
      }}
    >
      <div className="grid grid-cols-[auto_minmax(0,1fr)] items-center gap-x-3 gap-y-1.5">
        <label htmlFor="datahaven-email">
          <Label>Email</Label>
        </label>
        <input
          id="datahaven-email"
          type="email"
          autoComplete="username"
          maxLength={254}
          value={email}
          onChange={(e) => setEmail(e.target.value)}
          className={cx(INPUT_CLASS, "min-w-0")}
        />
        <label htmlFor="datahaven-password">
          <Label>Password</Label>
        </label>
        <input
          id="datahaven-password"
          type="password"
          autoComplete="current-password"
          value={password}
          onChange={(e) => setPassword(e.target.value)}
          className={cx(INPUT_CLASS, "min-w-0")}
        />
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <NeonButton type="submit" disabled={!ready || signIn.pending} className="flex items-center gap-2 px-4 py-2">
          {signIn.pending && <Loader2 size={14} className="animate-spin" />}
          <Either on={signIn.pending} yes="Signing in…" no="Sign in" glitch />
        </NeonButton>
      </div>
      <ActionStatus pending={signIn.pending} error={signIn.error} />
      <Hint>{PASSWORD_KEPT}</Hint>
    </form>
  );
}
