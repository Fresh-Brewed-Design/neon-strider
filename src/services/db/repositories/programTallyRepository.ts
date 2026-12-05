import { invoke } from "@tauri-apps/api/core";
import type { ProgramTally } from "../../../ipc";
import { ProgramTallySchema } from "../schema";

/** PROGRAM_TALLY (#583): how often each program ran, counted by Rust from the saved walks. */
export const ProgramTallyRepository = {
  /** One tally per program (by id) the saved walks ran; none for a program never run. */
  async getAll(): Promise<ProgramTally[]> {
    const raw = await invoke<unknown[] | null>("program_tally");
    return (raw ?? []).map((r) => ProgramTallySchema.parse(r));
  },
};
