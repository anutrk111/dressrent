'use client';

export type CalendarItem = {
  id: string;
  title: string;
  start: string;
  end: string;
  source?: 'website' | 'desk';
};

const WEEKDAYS = ['Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat', 'Sun'];

function iso(date: Date) {
  const month = String(date.getMonth() + 1).padStart(2, '0');
  const day = String(date.getDate()).padStart(2, '0');
  return `${date.getFullYear()}-${month}-${day}`;
}

function cells(year: number, month: number) {
  const first = new Date(year, month, 1);
  const lead = (first.getDay() + 6) % 7;
  const count = new Date(year, month + 1, 0).getDate();
  const days: Array<Date | null> = [];
  for (let index = 0; index < lead; index += 1) days.push(null);
  for (let day = 1; day <= count; day += 1) days.push(new Date(year, month, day));
  while (days.length % 7 !== 0) days.push(null);
  return days;
}

export function BookingCalendar({
  year,
  month,
  items,
  selected,
  onSelect,
  onShift,
}: {
  year: number;
  month: number;
  items: CalendarItem[];
  selected: string;
  onSelect: (id: string) => void;
  onShift: (delta: number) => void;
}) {
  const label = new Date(year, month, 1).toLocaleDateString('en-GB', { month: 'long', year: 'numeric' });
  const days = cells(year, month);
  return (
    <div className="rounded-2xl bg-white p-3">
      <div className="mb-3 flex items-center justify-between">
        <button type="button" onClick={() => onShift(-1)} className="rounded-full px-3 py-1 text-sm">Previous</button>
        <p className="font-medium">{label}</p>
        <button type="button" onClick={() => onShift(1)} className="rounded-full px-3 py-1 text-sm">Next</button>
      </div>
      <div className="grid grid-cols-7 gap-1 text-center text-xs text-[#8d867e]">
        {WEEKDAYS.map((day) => <div key={day} className="py-1">{day}</div>)}
      </div>
      <div className="grid grid-cols-7 gap-1">
        {days.map((day, index) => {
          if (!day) return <div key={`pad-${index}`} className="min-h-24 rounded-xl bg-[#f7f4ef]" />;
          const key = iso(day);
          const events = items.filter((item) => item.start <= key && key <= item.end);
          return (
            <div key={key} className="min-h-24 rounded-xl bg-[#f7f4ef] p-1">
              <p className="text-xs text-[#6f6862]">{day.getDate()}</p>
              <div className="mt-1 grid gap-1">
                {events.slice(0, 3).map((event) => (
                  <button
                    key={event.id}
                    type="button"
                    onClick={() => onSelect(event.id)}
                    className={`truncate rounded px-1 py-0.5 text-left text-[11px] text-white ${event.source === 'website' ? 'bg-[#161311]' : event.source === 'desk' ? 'bg-[#8a6412]' : 'bg-[#8d234c]'} ${selected === event.id ? 'ring-2 ring-[#e2b15a]' : ''}`}
                  >
                    {event.title}
                  </button>
                ))}
                {events.length > 3 ? <p className="text-[10px] text-[#8d867e]">+{events.length - 3}</p> : null}
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}
