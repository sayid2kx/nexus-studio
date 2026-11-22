import * as React from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { cn } from "@/lib/utils";

const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 whitespace-nowrap rounded-[12px] text-[13px] font-medium transition-all focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-teal-bright/40 disabled:pointer-events-none disabled:opacity-50 select-none active:scale-[0.98]",
  {
    variants: {
      variant: {
        default:
          "bg-teal-core text-white shadow-send hover:brightness-110 active:brightness-95",
        teal:
          "bg-teal-bright text-white shadow-send hover:brightness-110",
        destructive:
          "bg-ember/14 text-ember border border-ember/20 hover:bg-ember/22",
        outline:
          "border border-line bg-panel-soft text-frost hover:bg-panel-hover hover:border-line/80",
        secondary:
          "bg-panel-soft text-frost-dim hover:bg-panel-hover hover:text-frost",
        ghost:
          "text-frost-dim hover:bg-panel-soft hover:text-frost",
        link:
          "text-teal-bright underline-offset-4 hover:underline",
        subtle:
          "bg-teal-bright/12 text-teal-bright hover:bg-teal-bright/18 border border-teal-bright/20",
      },
      size: {
        default: "h-9 px-4 py-2",
        sm: "h-8 rounded-[10px] px-3 text-[12px]",
        lg: "h-10 rounded-[14px] px-6 text-[14px]",
        icon: "h-8 w-8 rounded-[10px]",
        "icon-sm": "h-7 w-7 rounded-[8px]",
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
