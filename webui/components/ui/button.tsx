import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const buttonVariants = cva(
  "inline-flex items-center justify-center gap-1.5 whitespace-nowrap text-sm font-medium transition-all duration-150 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-live focus-visible:ring-offset-2 disabled:pointer-events-none disabled:opacity-40 select-none active:scale-[0.98]",
  {
    variants: {
      variant: {
        default:
          "bg-primary text-primary-fg shadow-raised hover:opacity-90",
        secondary:
          "border border-line bg-surface-2 text-fg hover:bg-surface-3",
        ghost:
          "text-fg-muted hover:text-fg hover:bg-surface-2",
        destructive:
          "bg-err-soft text-err border border-err/25 hover:bg-err/20",
        outline:
          "border border-line bg-transparent text-fg hover:bg-surface-2",
        link:
          "text-live underline-offset-4 hover:underline",
        subtle:
          "bg-live-soft text-live hover:bg-live/20 border border-live/20",
        teal:
          "bg-primary text-primary-fg shadow-raised hover:opacity-90",
      },
      size: {
        sm: "h-7 px-2.5 text-xs rounded-md", // 28px
        default: "h-8 px-3 text-xs rounded-md", // 32px
        md: "h-9 px-3.5 text-sm rounded-md", // 36px
        lg: "h-11 px-5 text-sm rounded-lg", // 44px
        icon: "h-8 w-8 rounded-md",
        "icon-sm": "h-7 w-7 rounded-md",
      },
    },
    defaultVariants: {
      variant: "default",
      size: "default",
    },
  }
);

export interface ButtonProps
  extends React.ButtonHTMLAttributes<HTMLButtonElement>,
    VariantProps<typeof buttonVariants> {
  asChild?: boolean;
}

const Button = React.forwardRef<HTMLButtonElement, ButtonProps>(
  ({ className, variant, size, asChild = false, ...props }, ref) => {
    const Comp = asChild ? Slot : "button";
    return (
      <Comp
        className={cn(buttonVariants({ variant, size, className }))}
        ref={ref}
        {...props}
      />
    );
  }
);
Button.displayName = "Button";

export { Button, buttonVariants };
