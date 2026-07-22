import { Toaster as Sonner } from 'sonner'

type ToasterProps = React.ComponentProps<typeof Sonner>

function Toaster({ ...props }: ToasterProps) {
  return (
    <Sonner
      className="toaster group"
      toastOptions={{
        classNames: {
          toast: 'group toast group-[.toaster]:bg-bg-card group-[.toaster]:text-text-primary group-[.toaster]:border-border group-[.toaster]:shadow-lg',
          description: 'group-[.toast]:text-text-muted',
          actionButton: 'group-[.toast]:bg-brand-primary group-[.toast]:text-white',
          cancelButton: 'group-[.toast]:bg-bg-hover group-[.toast]:text-text-secondary',
        },
      }}
      {...props}
    />
  )
}

export { Toaster }
