import { atom } from 'jotai';

export type PingState = {
  roundtrip: number | undefined;
  roundtripAvg: number | undefined;
  failCount: number;
  networkQuality: number;
};

export const lastPingedAtAtom = atom<number | null>(null);
export const pingAtom = atom({} as PingState);

export type InputTiming = {
  seq: number;
  waitUs: number;
  serviceUs: number;
  delivered?: number;
  publicationUs?: number;
  writerUs?: number;
};
export const inputTimingAtom = atom<InputTiming | null>(null);
