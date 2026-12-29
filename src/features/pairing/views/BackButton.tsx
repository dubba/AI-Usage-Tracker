import { ArrowLeftIcon } from "../../../shared/ui/icons";

export function BackButton({ onClick }: { onClick: () => void }) {
  return (
    <button type="button" className="button ghost button-tertiary pairing-back-btn" onClick={onClick}>
      <ArrowLeftIcon />
      <span>Back</span>
    </button>
  );
}
