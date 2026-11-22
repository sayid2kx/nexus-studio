import * as React from "react";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const badgeVariants = cva(
  "inline-flex items-center gap-1.5 rounded-full px-2.5 py-0.5 text-[11px] font-semibold transition-colors focus:outline-none focus:ring-2 focus:ring-teal-bright/40",
  {
    variants: {
      variant: {
        default:
          "border border-transparent bg-teal-core text-white",
        secondary:
          "border border-line bg-panel-soft text-frost-dim",
        destructive:
          "border border-ember/25 bg-ember/15 text-ember",
        outline:
          "border border-line text-frost",
        teal:
          "border border-teal-bright/25 bg-teal-bright/15 text-teal-bright",
        amber:
          "border border-amber-hint/25 bg-amber-hint/15 text-amber-hint",
        violet:
          "border border-violet-frost/25 bg-violet-frost/15 text-violet-frost",
        mint:
          "border border-mint/25 bg-mint/15 text-mint",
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
