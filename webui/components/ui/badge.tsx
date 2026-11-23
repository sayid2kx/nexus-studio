import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const badgeVariants = cva(
  "inline-flex items-center gap-1 rounded-full px-2 py-0.5 text-2xs font-medium transition-colors select-none",
  {
    variants: {
      variant: {
        default:
          "border border-live/25 bg-live-soft text-live",
        secondary:
          "border border-line bg-surface-2 text-fg-muted",
        destructive:
          "border border-err/25 bg-err-soft text-err",
        outline:
          "border border-line bg-transparent text-fg",
        teal:
          "border border-live/25 bg-live-soft text-live",
        amber:
          "border border-attn/25 bg-attn-soft text-attn",
        mint:
          "border border-ok/25 bg-ok-soft text-ok",
        violet:
          "border border-line bg-surface-2 text-fg-muted",
      },
    },
    defaultVariants: {
      variant: "default",
    },
  }
);

export interface BadgeProps
  extends React.HTMLAttributes<HTMLDivElement>,
    VariantProps<typeof badgeVariants> {}

function Badge({ className, variant, ...props }: BadgeProps) {
  return (
    <div className={cn(badgeVariants({ variant }), className)} {...props} />
  );
}

export { Badge, badgeVariants };
