export type SerializedMessage = {
  type: string;
  createdAt: number;
  roundId: number | null;
} & Partial<{
  text: string;
  html: string;
  times: number;
  node?: HTMLElement | string;
}>;

export type Page = {
  isMain: boolean;
  id: string;
  name: string;
  acceptedTypes: Record<string, boolean>;
  unreadCount: number;
  hideUnreadCount: boolean;
  createdAt: number;
};
