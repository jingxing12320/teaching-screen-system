import { Entity, PrimaryGeneratedColumn, Column, ManyToOne, CreateDateColumn } from 'typeorm';
import { ReservationActivity } from './reservation-activity.entity';
import { TimeSlot } from './time-slot.entity';
@Entity()
export class ReservationRecord {
  @PrimaryGeneratedColumn()
  id: number;

  @ManyToOne(() => ReservationActivity)
  activity: ReservationActivity;

  @Column()
  studentId: string; // 学号

  @ManyToOne(() => TimeSlot)
  timeSlot: TimeSlot; // 最终定下的上课时间

  // ✅ 换成普通字符串：
  @Column({ type: 'varchar', default: 'LOTTERY' })
  method: string;

// 直接用这个装饰器，它会自动适配任何数据库（SQLite会自动转成 datetime）
  @CreateDateColumn()
  createdAt: Date;
}